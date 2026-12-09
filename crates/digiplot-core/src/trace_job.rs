//! An Auto-trace as a job that can run elsewhere (a Web Worker with its own WASM instance).
//!
//! A [`TraceJob`] is everything an Auto-trace reads besides the image: the Figure's Crop region,
//! Calibration and snap-x values, the Dataset's colour, metric, tolerance and Trace zones, and
//! the other Datasets' curves a Line may follow where it is hidden. It serialises to JSON, so a
//! page can post it to a worker; [`run_trace_job_bytes`] decodes the image, runs the job and
//! answers with the Points as JSON. The page then applies the Points to the Project as one
//! undoable edit with [`crate::apply_traced_points`].
//!
//! `Operation::AutoTrace` builds the same job and runs it in place, so both paths trace alike.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::project::{Figure, Point, Project, ZoneStamp};
use crate::trace::{
    ColourMetric, CoveringCurve, LineSampling, TraceError, TraceKind, TraceResult,
    auto_trace_covered,
};

/// What a job was made from: the Project's state when it was built, and the Figure and Dataset it
/// is for. A result is applied only while the Project is still in that state
/// ([`crate::apply_traced_points`]), so Points never land in another Dataset or Figure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceIdentity {
    /// A fingerprint of the whole Project (see [`TraceIdentity::of`]).
    pub stamp: u64,
    pub figure: usize,
    pub dataset: usize,
    pub dataset_name: String,
}

impl TraceIdentity {
    /// The identity of the Dataset at `dataset` of the Figure at `figure` in `project` as it is
    /// now. The caller has checked that both exist.
    pub fn of(project: &Project, figure: usize, dataset: usize) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(project)
            .unwrap_or_default()
            .hash(&mut hasher);
        Self {
            stamp: hasher.finish(),
            figure,
            dataset,
            dataset_name: project.figures[figure].datasets[dataset].name.clone(),
        }
    }
}

/// One Auto-trace, ready to run: see the module doc.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceJob {
    /// The Figure without its Datasets: the trace reads its Crop region, Calibration and snap-x.
    pub figure: Figure,
    /// Index and name of the Dataset traced, for the message.
    pub dataset: usize,
    pub dataset_name: String,
    pub colour: [u8; 3],
    pub kind: TraceKind,
    pub n: Option<usize>,
    pub sampling: LineSampling,
    pub metric: ColourMetric,
    pub tolerance: f64,
    pub zones: Vec<ZoneStamp>,
    pub covering: Vec<CoveringCurve>,
    /// What the job was made from, to check a result against; `None` for a job run in place.
    #[serde(default)]
    pub identity: Option<TraceIdentity>,
}

/// What a job found: the Points and the sentence that says how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceOutput {
    pub points: Vec<Point>,
    pub message: String,
    /// The job's identity, handed back for [`crate::apply_traced_points`].
    #[serde(default)]
    pub identity: Option<TraceIdentity>,
}

impl TraceJob {
    /// The job that traces the Dataset at `dataset` of `figure`. `metric` and `tolerance` left
    /// out are the Dataset's own (see [`crate::Dataset::trace_settings`]); `follow_hidden` left
    /// out is `true`. The caller has checked that the Dataset exists.
    pub fn new(
        figure: &Figure,
        dataset: usize,
        kind: TraceKind,
        (n, sampling): (Option<usize>, LineSampling),
        (metric, tolerance): (Option<ColourMetric>, Option<f64>),
        follow_hidden: Option<bool>,
    ) -> Self {
        let (metric, tolerance) = figure.datasets[dataset].trace_settings(metric, tolerance);
        let covering = if follow_hidden.unwrap_or(true) {
            (0..figure.datasets.len())
                .filter(|&other| other != dataset)
                .map(|other| {
                    let (metric, tolerance) = figure.datasets[other].trace_settings(None, None);
                    CoveringCurve {
                        name: figure.datasets[other].name.clone(),
                        colour: figure.colour_of(other),
                        metric,
                        tolerance,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut lean = figure.clone();
        lean.datasets.clear();
        Self {
            figure: lean,
            dataset,
            dataset_name: figure.datasets[dataset].name.clone(),
            colour: figure.colour_of(dataset),
            kind,
            n,
            sampling,
            metric,
            tolerance,
            zones: figure.datasets[dataset].zones.clone(),
            covering,
            identity: None,
        }
    }

    /// The same job, bound to the Project state it was made from.
    pub fn with_identity(mut self, identity: TraceIdentity) -> Self {
        self.identity = Some(identity);
        self
    }

    /// Run the trace on `image`.
    pub fn run(&self, image: &RgbaImage) -> Result<TraceResult, TraceError> {
        auto_trace_covered(
            image,
            &self.figure,
            self.colour,
            self.kind,
            (self.n, self.sampling),
            (self.metric, self.tolerance),
            &self.zones,
            &self.covering,
        )
    }

    /// The sentence on a result, for the status line or the agent.
    pub fn describe(&self, traced: &TraceResult) -> String {
        let mut message = format!(
            "dataset {} `{}`: {} (colour metric {}, tolerance {})",
            self.dataset,
            self.dataset_name,
            traced.describe(),
            self.metric.name(),
            self.tolerance
        );
        if !self.zones.is_empty() {
            message.push_str(&format!(
                "; limited by its {} trace zone stamps",
                self.zones.len()
            ));
        }
        message
    }

    /// Run on `image` and give the Points with their sentence.
    pub fn output(&self, image: &RgbaImage) -> Result<TraceOutput, TraceError> {
        let traced = self.run(image)?;
        Ok(TraceOutput {
            message: self.describe(&traced),
            points: traced.points,
            identity: self.identity.clone(),
        })
    }
}

/// The worker's whole job: decode the image (PNG or JPEG bytes), read the job from its JSON, run
/// it and answer with the [`TraceOutput`] as JSON. The error is the text to show the user.
pub fn run_trace_job_bytes(image: &[u8], job: &str) -> Result<String, String> {
    let job: TraceJob =
        serde_json::from_str(job).map_err(|e| format!("The trace job is not valid: {e}."))?;
    let image = image::load_from_memory(image)
        .map_err(|e| format!("The image could not be read: {e}."))?
        .to_rgba8();
    let output = job.output(&image).map_err(|e| e.to_string())?;
    serde_json::to_string(&output).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{CalibrationPoint, CalibrationSlot};
    use crate::project::{Dataset, Project};

    /// A white 200x120 image with a red horizontal bar, and a Figure with a complete calibration.
    fn plot() -> (RgbaImage, Figure) {
        let mut image = RgbaImage::from_pixel(200, 120, image::Rgba([255, 255, 255, 255]));
        for x in 20..180 {
            for y in 58..62 {
                image.put_pixel(x, y, image::Rgba([230, 25, 75, 255]));
            }
        }
        let mut figure = Project::new("job").figures.remove(0);
        figure.image_width = 200;
        figure.image_height = 120;
        let cal = &mut figure.calibration;
        for (slot, px, py, value) in [
            (CalibrationSlot::X1, 20.0, 100.0, 0.0),
            (CalibrationSlot::X2, 180.0, 100.0, 10.0),
            (CalibrationSlot::Y1, 20.0, 100.0, 0.0),
            (CalibrationSlot::Y2, 20.0, 20.0, 8.0),
        ] {
            cal.set_point(slot, CalibrationPoint { px, py, value })
                .unwrap();
        }
        figure.add_dataset("red").unwrap();
        figure.datasets[0].colour = Some([230, 25, 75]);
        (image, figure)
    }

    #[test]
    fn a_job_through_json_and_png_bytes_gives_the_points_of_the_in_place_trace() {
        let (image, figure) = plot();
        let job = TraceJob::new(
            &figure,
            0,
            TraceKind::Line,
            (Some(5), LineSampling::EvenInX),
            (None, None),
            None,
        );
        let direct = job.output(&image).expect("traces");
        assert_eq!(direct.points.len(), 5);

        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let json = serde_json::to_string(&job).unwrap();
        let answer = run_trace_job_bytes(&png, &json).expect("runs");
        let worker: TraceOutput = serde_json::from_str(&answer).unwrap();
        assert_eq!(worker, direct);
        assert!(worker.message.contains("dataset 0 `red`"));
    }

    #[test]
    fn a_job_refused_by_the_trace_says_why() {
        let (image, mut figure) = plot();
        figure.datasets[0] = Dataset {
            colour: Some([0, 0, 255]),
            ..figure.datasets[0].clone()
        };
        let job = TraceJob::new(
            &figure,
            0,
            TraceKind::Line,
            (Some(5), LineSampling::EvenAlongCurve),
            (None, None),
            None,
        );
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let err = run_trace_job_bytes(&png, &serde_json::to_string(&job).unwrap()).unwrap_err();
        assert!(!err.is_empty());
        assert!(
            run_trace_job_bytes(&png, "{")
                .unwrap_err()
                .contains("not valid")
        );
    }

    use crate::history::History;
    use crate::ops::{DatasetRef, OpError, Operation, apply_traced_points, apply_with_image};

    fn run_job(image: &RgbaImage, history: &History) -> (TraceJob, TraceOutput) {
        run_job_n(image, history, 5)
    }

    fn run_job_n(image: &RgbaImage, history: &History, n: usize) -> (TraceJob, TraceOutput) {
        let figure = &history.project().figures[0];
        let job = TraceJob::new(
            figure,
            0,
            TraceKind::Line,
            (Some(n), LineSampling::EvenInX),
            (None, None),
            None,
        )
        .with_identity(TraceIdentity::of(history.project(), 0, 0));
        let output = job.output(image).expect("traces");
        (job, output)
    }

    fn history() -> (RgbaImage, History) {
        let (image, figure) = plot();
        (image, History::new(Project::from_figure("job", figure)))
    }

    fn apply(
        history: &mut History,
        out: &TraceOutput,
        replace: bool,
    ) -> Result<crate::OpOutcome, OpError> {
        apply_traced_points(
            history,
            out.identity.as_ref().unwrap(),
            out.points.clone(),
            &out.message,
            replace,
        )
    }

    #[test]
    fn traced_points_are_one_undo_step_with_new_points_and_changed() {
        let (image, mut h) = history();
        let (_, out) = run_job(&image, &h);
        let outcome = apply(&mut h, &out, false).expect("applies");
        assert!(outcome.changed);
        assert_eq!(outcome.dataset, Some(0));
        assert_eq!(outcome.new_points, vec![0, 1, 2, 3, 4]);
        assert_eq!(outcome.message, out.message);
        assert_eq!(h.project().figures[0].datasets[0].points, out.points);
        assert!(h.undo());
        assert!(h.project().figures[0].datasets[0].points.is_empty());
        assert!(!h.can_undo(), "the trace was one step");
    }

    #[test]
    fn a_dataset_with_points_is_refused_without_replace_and_replaced_with_it() {
        let (image, mut h) = history();
        let (_, out) = run_job(&image, &h);
        apply(&mut h, &out, false).unwrap();
        let (_, again) = run_job_n(&image, &h, 3);
        let before = h.clone();
        let err = apply(&mut h, &again, false).unwrap_err();
        assert!(matches!(err, OpError::DatasetNotEmpty { points: 5, .. }));
        assert_eq!(h, before, "a refusal leaves the History untouched");
        let outcome = apply(&mut h, &again, true).expect("replaces");
        assert!(outcome.message.ends_with("; replaced its 5 earlier points"));
        assert!(h.undo());
        assert_eq!(h.project().figures[0].datasets[0].points, out.points);
    }

    #[test]
    fn a_missing_dataset_is_refused() {
        let (image, mut h) = history();
        let (_, mut out) = run_job(&image, &h);
        out.identity.as_mut().unwrap().dataset = 3;
        let before = h.clone();
        let err = apply(&mut h, &out, false).unwrap_err();
        assert!(matches!(err, OpError::NoSuchDataset { .. }));
        assert_eq!(h, before);
    }

    #[test]
    fn a_result_for_a_changed_project_is_stale_and_refused() {
        let (image, mut h) = history();
        let (_, out) = run_job(&image, &h);
        // Any edit after the job was made: here another Dataset (what a new tab or edit would do).
        h.edit_figure(0, |f| f.add_dataset("other")).unwrap();
        let before = h.clone();
        let err = apply(&mut h, &out, false).unwrap_err();
        assert!(matches!(err, OpError::StaleTrace { .. }), "{err}");
        assert!(err.to_string().contains("trace again"));
        assert_eq!(h, before);
    }

    #[test]
    fn auto_trace_operation_and_the_job_path_give_the_same_points_and_message() {
        let (image, mut by_op) = history();
        let mut by_job = by_op.clone();
        let op = Operation::AutoTrace {
            dataset: DatasetRef::Index(0),
            kind: TraceKind::Line,
            n: Some(5),
            metric: None,
            tolerance: None,
            replace: false,
            sampling: LineSampling::EvenInX,
            follow_hidden: None,
        };
        let expected = apply_with_image(&mut by_op, 0, op, Some(&image)).expect("op");
        let (_, out) = run_job(&image, &by_job);
        let got = apply(&mut by_job, &out, false).expect("job path");
        assert_eq!(by_job.project(), by_op.project());
        assert_eq!(got.message, expected.message);
        assert_eq!(got.new_points, expected.new_points);
        assert_eq!(got.changed, expected.changed);
        // Pinned: the Points of the red bar (calibration x 0..10 over pixels 20..180).
        let xs: Vec<f64> = out.points.iter().map(|p| p.px).collect();
        assert_eq!(xs.len(), 5);
        assert!(
            out.message
                .starts_with("dataset 0 `red`: traced the line with 5 points")
        );
    }
}
