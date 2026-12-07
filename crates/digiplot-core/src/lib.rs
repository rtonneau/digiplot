//! digiplot core: the digitisation model, with no UI.
//!
//! Planned here: axis calibration (pixel to data coordinates, linear and log axes), datasets of
//! picked points, and the export in the WebPlotDigitizer JSON subset that LiterArthur imports
//! (see `docs/literarthur-interface.md`). Nothing is implemented yet.

/// The crate version, as built.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
