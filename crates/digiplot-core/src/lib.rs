//! digiplot core: the digitisation model, with no UI.
//!
//! The model: a [`Project`] holds a [`Calibration`] (pixel to data value, linear or log10 axes),
//! named [`Dataset`]s of picked [`Point`]s (stored as pixels), an optional [`CropRegion`] and
//! LiterArthur [`Metadata`]. [`History`] gives undo/redo over Project snapshots. [`export_wpd`]
//! writes the Export, the WebPlotDigitizer JSON subset that LiterArthur imports (see
//! `docs/literarthur-interface.md`), and [`digitise_command`] the `literarthur digitise` line.
//!
//! Pixel coordinates are `f64` in the full source image, with y pointing down.

pub mod calibration;
pub mod colours;
pub mod export;
pub mod history;
pub mod io;
pub mod metadata;
pub mod overlay;
pub mod project;

pub use calibration::{
    AxisScale, Calibration, CalibrationError, CalibrationPoint, CalibrationSlot,
};
pub use colours::{image_colours, starting_colour};
pub use export::{
    ExportError, digitise_args, digitise_command, export_file_name, export_name, export_order,
    export_wpd, format_value, round_significant, save_export,
};
pub use history::History;
pub use image::RgbaImage;
pub use io::{FORMAT_VERSION, IoError};
pub use metadata::{Metadata, RecordType, Source, XCondition};
pub use overlay::{PALETTE, dataset_colour, overlay_file_name, render_overlay, save_overlay};
pub use project::{CropRegion, Dataset, Point, Project, ProjectError};

/// The crate version, as built.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
