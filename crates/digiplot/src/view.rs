//! Screen ↔ image coordinate mapping for the canvas lives in `digiplot_core::editor::view`
//! (Slint-free, so it is unit-tested and shared with a web build); re-exported here so the window
//! code reaches it as `view::`.

pub use digiplot_core::editor::view::*;
