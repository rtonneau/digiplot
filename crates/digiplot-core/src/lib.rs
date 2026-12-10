//! digiplot core: the digitisation model, with no UI.
//!
//! The model: a [`Project`] holds the Shared metadata and one or more [`Figure`]s. A Figure holds
//! a [`Calibration`] (pixel to data value, linear or log10 axes), named [`Dataset`]s of picked
//! [`Point`]s (stored as pixels), an optional [`CropRegion`] and LiterArthur [`Metadata`]; the
//! per-image work (Operations, Export, Overlay, Agent view) is on a Figure. [`History`] gives
//! undo/redo over Project snapshots. [`export_wpd`] writes the Export, the WebPlotDigitizer JSON
//! subset that LiterArthur imports (see `docs/literarthur-interface.md`), and [`digitise_command`]
//! the `literarthur digitise` line.
//!
//! [`Operation`] is the vocabulary an agent changes a Figure with, applied to a [`History`] by
//! [`apply`] (one undo step each); [`ProjectState`] summarises a Figure for it, and
//! [`ProjectFile`] guards the Project files (`project.json` and each Figure's `figure.json`)
//! against a second writer and knows where each Figure's files are. [`detect_axes`] finds the
//! plot's axis lines and tick pixels (candidates for the Calibration, which it never sets), and
//! [`auto_trace`] finds a curve or marker symbols of a colour (the `auto_trace` Operation, which
//! needs the source image: [`apply_with_image`]). [`snap_to_line`] is the Snap: a position moved onto
//! the centre of the nearest straight line or crossing of the image (for the Calibration click). [`control`] is the Control port protocol by
//! which `digiplot-mcp --connect` drives a window started with `digiplot --control` (Live mode).
//!
//! Pixel coordinates are `f64` in the full source image, with y pointing down.

#[cfg(feature = "agent")]
pub mod agent_view;
pub mod axes;
pub mod calibration;
pub mod colours;
#[cfg(feature = "control")]
pub mod control;
pub mod editor;
pub mod export;
pub mod history;
pub mod io;
pub mod markers;
pub mod metadata;
pub mod ops;
pub mod overlay;
pub mod point_snap;
pub mod project;
pub mod project_file;
pub mod snap;
pub mod trace;
pub mod trace_job;

#[cfg(feature = "agent")]
pub use agent_view::{
    AgentViewError, AgentViewInfo, DEFAULT_MAX_SIZE, render_agent_view,
    render_agent_view_with_zones,
};
pub use axes::{AxisLine, DARK_LUMINANCE, DetectedAxes, detect_axes, nearest_tick};
pub use calibration::{
    AxisScale, Calibration, CalibrationError, CalibrationPoint, CalibrationSlot,
};
pub use colours::{format_hex, image_colours, parse_hex, starting_colour};
pub use export::{
    BaseNameError, CsvLayout, ExportAllBytes, ExportAllZip, ExportError, ExportFormat,
    ExportFormats, MAX_BASE_NAME_CHARS, SkipReason, digitise_args, digitise_command,
    export_all_bytes, export_all_zip, export_all_zip_name, export_csv, export_figure_bytes,
    export_file_name, export_name, export_order, export_wpd, format_value, round_significant,
    validate_base_name,
};
#[cfg(feature = "fs")]
pub use export::{
    ExportAllReport, ExportToError, ExportToPlan, export_all, export_to, plan_export_to,
    save_export,
};
pub use history::{History, StepReport};
pub use image::RgbaImage;
#[cfg(feature = "fs")]
pub use io::{Dropped, Moved, ProjectFile, classify_dropped, move_project_folder};
pub use io::{
    FORMAT_VERSION, IoError, ProjectBytes, ProjectStamp, checked_image_bytes, decode_image_bytes,
    pasted_name,
};
pub use markers::{MAX_SYMBOL_SIZE, Marker, boxed_centroid, find_markers};
pub use metadata::{
    MetaField, Metadata, RecordType, SHARED_FIELDS, Source, UNSET, XCondition, field_text,
    format_snap_x, parse_snap_x, parse_value, set_field,
};
pub use ops::{
    CalibrationState, ColourSpec, DatasetRef, DatasetState, FigureInfo, FigureRef, MetaValue,
    OpError, OpOutcome, Operation, PointState, ProjectState, add_figure, apply, apply_shared_field,
    apply_traced_points, apply_with_image, remove_figure, rename_figure, resolve_figure,
    set_shared_field,
};
#[cfg(feature = "fs")]
pub use overlay::save_overlay;
pub use overlay::{
    PALETTE, dataset_colour, overlay_file_name, overlay_file_name_for, overlay_png_bytes,
    render_overlay,
};
pub use point_snap::{PointSnap, PointSnapKind, snap_point};
pub use project::{
    CropRegion, Dataset, Figure, MarkerList, Point, Project, ProjectError, SharedMetadata,
    ZoneMode, ZoneShape, ZoneStamp,
};
pub use snap::{Snap, SnapKind, SnapOptions, snap_to_line};
pub use trace::{
    ColourMetric, CoveringCurve, DEFAULT_DELTA_E_TOLERANCE, DEFAULT_POINTS, DEFAULT_RGB_TOLERANCE,
    LineSampling, MAX_POINTS, TraceError, TraceKind, TraceResult, ZoneCell, ZoneMask, auto_trace,
    auto_trace_covered, auto_trace_with_zones, delta_e, detect_markers_in_area, rasterise_zones,
    srgb_to_lab,
};

pub use trace_job::{TraceIdentity, TraceJob, TraceOutput, run_trace_job_bytes};

/// The crate version, as built.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
