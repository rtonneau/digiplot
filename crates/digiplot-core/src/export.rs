//! Export: the WebPlotDigitizer (WPD) 4.x JSON that `literarthur digitise` imports, and the
//! `literarthur digitise …` command line that imports it.
//!
//! The shape (see `docs/literarthur-interface.md`; LiterArthur reads only a non-empty `axesColl`,
//! `datasetColl[].name` and `datasetColl[].data[].value`):
//!
//! ```text
//! { "version": [4, 2],
//!   "axesColl": [ { "name": "XY", "type": "XYAxes", "isLogX", "isLogY", "noRotation",
//!                   "calibrationPoints": [ {px, py, dx, dy} × 4: X1, X2, Y1, Y2 ] } ],
//!   "datasetColl": [ { "name", "axesName": "XY", "data": [ {x, y, value: [x, y]} ] } ] }
//! ```
//!
//! Every number is rounded to 6 significant digits and written as a JSON float (ADR 0003): `10.0`,
//! never `10`, because LiterArthur keeps a JSON integer an integer record. The text depends only on
//! the Figure, so exporting twice, or after save and reopen, gives the same bytes.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
#[cfg(feature = "fs")]
use std::fs;
use std::io;
use std::path::Path;
#[cfg(feature = "fs")]
use std::path::PathBuf;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::calibration::{AxisScale, CalibrationError};
#[cfg(feature = "fs")]
use crate::io::IoError;
use crate::overlay::{overlay_file_name_for, overlay_png_bytes, render_overlay};
#[cfg(feature = "fs")]
use crate::overlay::{render_saved_overlay, write_overlay_png};
use crate::project::{Figure, Project};

/// WPD version written in the Export.
pub const WPD_VERSION: [u32; 2] = [4, 2];
/// Significant digits of every exported number.
pub const SIGNIFICANT_DIGITS: usize = 6;
/// Name of the one axes entry, referenced by every dataset.
const AXES_NAME: &str = "XY";
/// Export name when neither the metadata figure nor the Figure slug gives a name.
const FALLBACK_NAME: &str = "export";

/// Why an Export was refused or could not be written.
#[derive(Debug)]
pub enum ExportError {
    /// The Calibration is incomplete or invalid.
    Calibration(CalibrationError),
    /// A Point's value is not a finite number (e.g. a log axis overflowed).
    NotFinite {
        dataset: String,
        point: usize,
    },
    /// A Dataset name is blank or used twice (only possible in a hand-edited Project file).
    DatasetName(String),
    Io(io::Error),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Calibration(e) => write!(f, "cannot export: {e}"),
            Self::NotFinite { dataset, point } => write!(
                f,
                "cannot export: point {point} of dataset `{dataset}` has no finite value"
            ),
            Self::DatasetName(n) => write!(
                f,
                "cannot export: dataset names must be non-blank and unique (`{n}`)"
            ),
            Self::Io(e) => write!(f, "cannot write the export: {e}"),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Calibration(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<CalibrationError> for ExportError {
    fn from(e: CalibrationError) -> Self {
        Self::Calibration(e)
    }
}

impl From<io::Error> for ExportError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// `x` rounded to [`SIGNIFICANT_DIGITS`] significant digits (decimal, half to even on the exact
/// binary value, as Python's `'%.6g'`); negative zero becomes zero. Non-finite input is returned
/// unchanged.
pub fn round_significant(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let r: f64 = format!("{:.*e}", SIGNIFICANT_DIGITS - 1, x)
        .parse()
        .expect("a formatted f64 parses");
    if r == 0.0 { 0.0 } else { r }
}

/// The Export text of a number: rounded by [`round_significant`], then written as Python's
/// `repr` of that float, so always a JSON float: `10.0`, `0.123457`, `1.5e-07`, `1.23457e+16`.
/// Plain decimals for exponents -4 to 15, scientific notation outside. A non-finite number has no
/// JSON form: it comes back as Rust writes it (`NaN`, `inf`); [`export_wpd`] never writes one.
pub fn format_value(x: f64) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let r = round_significant(x);
    let sci = format!("{r:e}"); // shortest digits: "1.5e-7", "1e1"
    let (mantissa, exp) = sci.split_once('e').expect("`{:e}` has an exponent");
    let exp: i32 = exp.parse().expect("`{:e}` exponent is an integer");
    if (-4..16).contains(&exp) {
        let plain = format!("{r}"); // shortest digits, never an exponent
        if plain.contains('.') {
            plain
        } else {
            plain + ".0"
        }
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exp.abs())
    }
}

/// The order in which the Export lists a Dataset's Points, as pick indexes: by x value rounded
/// with [`round_significant`], equal rounded x in pick order. `values` are the Dataset's data
/// values in pick order (see [`crate::Figure::dataset_values`]); the point list of a UI shows
/// them in this order so it matches the Export.
pub fn export_order(values: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    // Stable: equal x keep their pick order.
    order.sort_by(|&a, &b| {
        round_significant(values[a].0).total_cmp(&round_significant(values[b].0))
    });
    order
}

/// A Dataset as exported: name, colour, Points.
type ExportDataset<'a> = (&'a str, [u8; 3], Vec<Row>);

/// One exported Point: pixel, then rounded value.
#[derive(Clone, Copy)]
struct Row {
    px: f64,
    py: f64,
    x: f64,
    y: f64,
}

/// The Export of a Figure: WPD 4.x JSON text (UTF-8, `\n` line ends, final newline).
///
/// Refused without a complete Calibration. Datasets without Points are left out; the Points of a
/// Dataset are sorted by their (rounded) x value, ties in pick order.
pub fn export_wpd(figure: &Figure) -> Result<String, ExportError> {
    let cal = &figure.calibration;
    // Validates the whole Calibration, with the precise reason (incomplete, same pixel, ...).
    cal.to_value(0.0, 0.0)?;
    let (x1, x2, y1, y2) = match (cal.x1, cal.x2, cal.y1, cal.y2) {
        (Some(x1), Some(x2), Some(y1), Some(y2)) => (x1, x2, y1, y2),
        _ => return Err(CalibrationError::Incomplete.into()),
    };

    let datasets = dataset_rows(figure)?;

    let n = format_value;
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!(
        "  \"version\": [{}, {}],\n",
        WPD_VERSION[0], WPD_VERSION[1]
    ));
    out.push_str("  \"axesColl\": [\n    {\n");
    out.push_str(&format!("      \"name\": {},\n", json_string(AXES_NAME)));
    out.push_str("      \"type\": \"XYAxes\",\n");
    out.push_str(&format!(
        "      \"isLogX\": {},\n",
        cal.x_scale == AxisScale::Log10
    ));
    out.push_str(&format!(
        "      \"isLogY\": {},\n",
        cal.y_scale == AxisScale::Log10
    ));
    out.push_str(&format!(
        "      \"noRotation\": {},\n",
        !cal.rotation_correction
    ));
    out.push_str("      \"calibrationPoints\": [\n");
    // WPD's convention: X points carry (their x, Y1's y), Y points (X1's x, their y).
    let cps = [
        (x1, x1.value, y1.value),
        (x2, x2.value, y1.value),
        (y1, x1.value, y1.value),
        (y2, x1.value, y2.value),
    ];
    for (i, (p, dx, dy)) in cps.iter().enumerate() {
        out.push_str(&format!(
            "        {{\"px\": {}, \"py\": {}, \"dx\": {}, \"dy\": {}}}{}\n",
            n(p.px),
            n(p.py),
            n(*dx),
            n(*dy),
            comma(i, cps.len())
        ));
    }
    out.push_str("      ]\n    }\n  ],\n");
    if datasets.is_empty() {
        out.push_str("  \"datasetColl\": []\n");
    } else {
        out.push_str("  \"datasetColl\": [\n");
        for (i, (name, [cr, cg, cb], rows)) in datasets.iter().enumerate() {
            out.push_str("    {\n");
            out.push_str(&format!("      \"name\": {},\n", json_string(name)));
            out.push_str(&format!(
                "      \"axesName\": {},\n",
                json_string(AXES_NAME)
            ));
            // WPD serialises its colour as [r, g, b, a].
            out.push_str(&format!("      \"colorRGB\": [{cr}, {cg}, {cb}, 255],\n"));
            out.push_str("      \"data\": [\n");
            for (j, r) in rows.iter().enumerate() {
                out.push_str(&format!(
                    "        {{\"x\": {}, \"y\": {}, \"value\": [{}, {}]}}{}\n",
                    n(r.px),
                    n(r.py),
                    n(r.x),
                    n(r.y),
                    comma(j, rows.len())
                ));
            }
            out.push_str("      ]\n");
            out.push_str(&format!("    }}{}\n", comma(i, datasets.len())));
        }
        out.push_str("  ]\n");
    }
    out.push_str("}\n");
    Ok(out)
}

/// The Datasets with Points, each with its colour and its Points as exported: values rounded,
/// in [`export_order`]. Refused like [`export_wpd`] (Calibration, finite values, Dataset names).
fn dataset_rows(figure: &Figure) -> Result<Vec<ExportDataset<'_>>, ExportError> {
    let cal = &figure.calibration;
    cal.to_value(0.0, 0.0)?;
    let mut datasets: Vec<ExportDataset<'_>> = Vec::new();
    let mut names = HashSet::new();
    for (di, d) in figure
        .datasets
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.points.is_empty())
    {
        if d.name.trim().is_empty() || !names.insert(d.name.as_str()) {
            return Err(ExportError::DatasetName(d.name.clone()));
        }
        let mut rows = Vec::with_capacity(d.points.len());
        for (i, p) in d.points.iter().enumerate() {
            let (x, y) = cal.to_value(p.px, p.py)?;
            let finite = [p.px, p.py, x, y].iter().all(|n| n.is_finite());
            if !finite {
                return Err(ExportError::NotFinite {
                    dataset: d.name.clone(),
                    point: i,
                });
            }
            rows.push(Row {
                px: p.px,
                py: p.py,
                x: round_significant(x),
                y: round_significant(y),
            });
        }
        let values: Vec<(f64, f64)> = rows.iter().map(|r| (r.x, r.y)).collect();
        let rows: Vec<Row> = export_order(&values).iter().map(|&i| rows[i]).collect();
        datasets.push((d.name.as_str(), figure.colour_of(di), rows));
    }
    Ok(datasets)
}

fn comma(i: usize, len: usize) -> &'static str {
    if i + 1 < len { "," } else { "" }
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).expect("a string serialises")
}

/// Lowercase ASCII letters and digits, every other run of characters one `-`, none at either end:
/// `Fig. 35` → `fig-35`. Empty when `text` has no ASCII letter or digit.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            dash = true;
        }
    }
    out
}

/// Base name of the Export and the Overlay: the slug of the metadata figure name, else the
/// Figure's slug, else `export`; `-export` is added to `figure` and `project`, so the Export never
/// overwrites a Figure's `figure.json` (nor the `project.json` of a format-1 folder). Always a
/// plain file name (no spaces, no path separator, no leading dot).
pub fn export_name(figure: &Figure) -> String {
    let name = figure
        .metadata
        .figure
        .as_deref()
        .map(slug)
        .filter(|s| !s.is_empty())
        .or_else(|| Some(slug(&figure.slug)).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| FALLBACK_NAME.to_string());
    unreserved(&name)
}

/// Names the files kept beside the Exports have: `figure.json` in a Figure folder, `project.json`
/// in a format-1 Project folder.
const RESERVED_NAMES: [&str; 2] = ["figure", "project"];

/// An Export name that is not one of [`RESERVED_NAMES`]: `name`, or `<name>-export`.
pub(crate) fn unreserved(name: &str) -> String {
    if RESERVED_NAMES.contains(&name) {
        format!("{name}-export")
    } else {
        name.to_string()
    }
}

/// File name of the Export: `<export_name>.json`.
pub fn export_file_name(figure: &Figure) -> String {
    format!("{}.json", export_name(figure))
}

#[cfg(feature = "fs")]
/// Write the Export into `folder`, the Figure's folder (see [`crate::ProjectFile::figure_folder`]),
/// as [`export_file_name`], replacing an earlier one; returns its path.
pub fn save_export(figure: &Figure, folder: &Path) -> Result<PathBuf, ExportError> {
    let text = export_wpd(figure)?;
    let path = folder.join(export_file_name(figure));
    fs::write(&path, text)?;
    Ok(path)
}

/// Column layout of the CSV export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CsvLayout {
    /// `dataset,x,y` header, then one row per Point.
    #[default]
    Long,
    /// A row of Dataset names, an `X,Y` row, then the Datasets side by side (two columns each, a
    /// shorter Dataset leaves its cells empty).
    Wpd,
}

/// A CSV field, quoted when it holds a comma, a quote, or a line break (RFC 4180: a quote inside
/// is doubled).
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The Export of a Figure as CSV text (UTF-8, `\n` line ends, final newline), with the values and
/// order of [`export_wpd`] and the same refusals. Datasets without Points are left out.
pub fn export_csv(figure: &Figure, layout: CsvLayout) -> Result<String, ExportError> {
    let datasets = dataset_rows(figure)?;
    let mut out = String::new();
    match layout {
        CsvLayout::Long => {
            out.push_str("dataset,x,y\n");
            for (name, _, rows) in &datasets {
                let name = csv_field(name);
                for r in rows {
                    out.push_str(&format!(
                        "{name},{},{}\n",
                        format_value(r.x),
                        format_value(r.y)
                    ));
                }
            }
        }
        CsvLayout::Wpd => {
            let names: Vec<String> = datasets
                .iter()
                .map(|(n, _, _)| format!("{},", csv_field(n)))
                .collect();
            out.push_str(names.join(",").as_str());
            out.push('\n');
            out.push_str(&vec!["X,Y"; datasets.len()].join(","));
            out.push('\n');
            let height = datasets.iter().map(|d| d.2.len()).max().unwrap_or(0);
            for i in 0..height {
                let cells: Vec<String> = datasets
                    .iter()
                    .map(|(_, _, rows)| match rows.get(i) {
                        Some(r) => format!("{},{}", format_value(r.x), format_value(r.y)),
                        None => ",".to_string(),
                    })
                    .collect();
                out.push_str(&cells.join(","));
                out.push('\n');
            }
        }
    }
    Ok(out)
}

/// One of the three files of an Export (see [`export_to`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    /// `<base>.json`: the WebPlotDigitizer JSON ([`export_wpd`]).
    Json,
    /// `<base>.csv`: [`export_csv`].
    Csv,
    /// `<base>.overlay.png`: [`render_overlay`].
    Overlay,
}

impl ExportFormat {
    /// The formats in the order they are listed and written.
    pub const ALL: [ExportFormat; 3] = [Self::Json, Self::Csv, Self::Overlay];

    /// File name of this format for the base name `base`: `<base>.json`, `<base>.csv`,
    /// `<base>.overlay.png`.
    pub fn file_name(self, base: &str) -> String {
        match self {
            Self::Json => format!("{base}.json"),
            Self::Csv => format!("{base}.csv"),
            Self::Overlay => overlay_file_name_for(base),
        }
    }
}

/// Which formats [`export_to`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportFormats {
    pub json: bool,
    pub csv: bool,
    pub overlay: bool,
}

impl ExportFormats {
    /// All three formats.
    pub const ALL: ExportFormats = ExportFormats {
        json: true,
        csv: true,
        overlay: true,
    };

    /// Whether `format` is checked.
    pub fn contains(self, format: ExportFormat) -> bool {
        match format {
            ExportFormat::Json => self.json,
            ExportFormat::Csv => self.csv,
            ExportFormat::Overlay => self.overlay,
        }
    }

    /// Whether no format is checked.
    pub fn is_empty(self) -> bool {
        !(self.json || self.csv || self.overlay)
    }
}

/// Why a base name for [`export_to`] was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseNameError {
    /// Empty, or only white space.
    Empty,
    /// Starts or ends with white space.
    OuterSpace,
    /// Holds `/` or `\`: the name must not choose a folder.
    Separator,
    /// Holds `..`.
    ParentRef,
    /// Ends with a dot (Windows drops it, so the file would get another name).
    TrailingDot,
    /// Holds a character that Windows does not allow in a file name (`<>:"|?*` or a control
    /// character).
    InvalidChar(char),
    /// A Windows device name (`CON`, `NUL`, `COM1`...), alone or before a dot.
    DeviceName(String),
    /// `figure` or `project`: the names of the Project files `figure.json` and `project.json`,
    /// which an Export into a Project folder would overwrite.
    ReservedName(String),
    /// Longer than [`MAX_BASE_NAME_CHARS`] characters.
    TooLong,
}

impl fmt::Display for BaseNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the name is empty"),
            Self::OuterSpace => write!(f, "the name must not start or end with a space"),
            Self::Separator => write!(f, "the name must not hold `/` or `\\`"),
            Self::ParentRef => write!(f, "the name must not hold `..`"),
            Self::TrailingDot => write!(f, "the name must not end with a dot"),
            Self::InvalidChar(c) => {
                write!(f, "the name must not hold {}", describe_invalid_char(*c))
            }
            Self::DeviceName(n) => write!(f, "`{n}` is a reserved Windows name"),
            Self::ReservedName(n) => write!(
                f,
                "`{n}` is the name of a Project file; choose another name"
            ),
            Self::TooLong => write!(
                f,
                "the name is longer than {MAX_BASE_NAME_CHARS} characters"
            ),
        }
    }
}

fn describe_invalid_char(c: char) -> String {
    if c.is_control() {
        format!("the control character U+{:04X}", u32::from(c))
    } else {
        format!("`{c}`")
    }
}

impl std::error::Error for BaseNameError {}

/// Longest base name [`export_to`] accepts, in characters: with the longest extension
/// (`.overlay.png`) the file name stays well below the 255 characters of NTFS.
pub const MAX_BASE_NAME_CHARS: usize = 200;

/// Windows device names, which cannot name a file (with or without an extension).
const DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Check a base name for [`export_to`]: non-empty, one plain file name (no path separator, no
/// `..`), no character Windows refuses in a file name, no trailing dot or space, not a device name
/// nor `figure` / `project`.
pub fn validate_base_name(base: &str) -> Result<(), BaseNameError> {
    if base.trim().is_empty() {
        return Err(BaseNameError::Empty);
    }
    if base.trim() != base {
        return Err(BaseNameError::OuterSpace);
    }
    if base.contains(['/', '\\']) {
        return Err(BaseNameError::Separator);
    }
    if base.contains("..") {
        return Err(BaseNameError::ParentRef);
    }
    if let Some(c) = base
        .chars()
        .find(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(BaseNameError::InvalidChar(c));
    }
    if base.ends_with('.') {
        return Err(BaseNameError::TrailingDot);
    }
    let stem = base.split('.').next().unwrap_or(base).trim_end();
    if DEVICE_NAMES.iter().any(|d| d.eq_ignore_ascii_case(stem)) {
        return Err(BaseNameError::DeviceName(stem.to_string()));
    }
    if let Some(r) = RESERVED_NAMES.iter().find(|r| r.eq_ignore_ascii_case(base)) {
        return Err(BaseNameError::ReservedName((*r).to_string()));
    }
    if base.chars().count() > MAX_BASE_NAME_CHARS {
        return Err(BaseNameError::TooLong);
    }
    Ok(())
}

#[cfg(feature = "fs")]
/// Why [`plan_export_to`] or [`export_to`] refused or failed. A refusal writes nothing.
#[derive(Debug)]
pub enum ExportToError {
    /// The base name is not acceptable.
    BaseName(BaseNameError),
    /// No format is checked.
    NoFormat,
    /// The destination is not an existing folder.
    MissingFolder(PathBuf),
    /// A folder has the name of a file to write.
    TargetIsFolder(PathBuf),
    /// The Figure cannot be exported (Calibration, values) or a file could not be written.
    Export(ExportError),
    /// The Figure's image could not be read for the Overlay, or the Overlay not written.
    Image(IoError),
}

#[cfg(feature = "fs")]
impl fmt::Display for ExportToError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BaseName(e) => write!(f, "cannot export: {e}"),
            Self::NoFormat => write!(f, "cannot export: no format is checked"),
            Self::MissingFolder(p) => {
                write!(f, "cannot export: `{}` is not a folder", p.display())
            }
            Self::TargetIsFolder(p) => write!(
                f,
                "cannot export: `{}` is a folder, not a file",
                p.display()
            ),
            Self::Export(e) => write!(f, "{e}"),
            Self::Image(e) => write!(f, "cannot export the overlay: {e}"),
        }
    }
}

#[cfg(feature = "fs")]
impl std::error::Error for ExportToError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::BaseName(e) => Some(e),
            Self::Export(e) => Some(e),
            Self::Image(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(feature = "fs")]
impl From<BaseNameError> for ExportToError {
    fn from(e: BaseNameError) -> Self {
        Self::BaseName(e)
    }
}

#[cfg(feature = "fs")]
impl From<ExportError> for ExportToError {
    fn from(e: ExportError) -> Self {
        Self::Export(e)
    }
}

#[cfg(feature = "fs")]
/// The files an Export-to would write, and which of them already exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportToPlan {
    /// Target path of each checked format, in [`ExportFormat::ALL`] order.
    pub targets: Vec<(ExportFormat, PathBuf)>,
    /// The targets that already exist (the clash list): [`export_to`] replaces them, so ask first.
    pub clashes: Vec<PathBuf>,
}

#[cfg(feature = "fs")]
impl ExportToPlan {
    /// The target paths, in order.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.targets.iter().map(|(_, p)| p.clone()).collect()
    }
}

#[cfg(feature = "fs")]
/// Where an Export-to of `formats` under the name `base_name` would write in `dest_folder`
/// (`<base>.json`, `<base>.csv`, `<base>.overlay.png`), and which of those files exist already.
/// Writes nothing. Refused: a bad base name ([`validate_base_name`]), no format, a destination
/// that is not an existing folder, a target that is a folder.
pub fn plan_export_to(
    dest_folder: &Path,
    base_name: &str,
    formats: ExportFormats,
) -> Result<ExportToPlan, ExportToError> {
    validate_base_name(base_name)?;
    if formats.is_empty() {
        return Err(ExportToError::NoFormat);
    }
    if !dest_folder.is_dir() {
        return Err(ExportToError::MissingFolder(dest_folder.to_path_buf()));
    }
    let mut plan = ExportToPlan {
        targets: Vec::new(),
        clashes: Vec::new(),
    };
    for format in ExportFormat::ALL {
        if !formats.contains(format) {
            continue;
        }
        let path = dest_folder.join(format.file_name(base_name));
        if path.is_dir() {
            return Err(ExportToError::TargetIsFolder(path));
        }
        if path.exists() {
            plan.clashes.push(path.clone());
        }
        plan.targets.push((format, path));
    }
    Ok(plan)
}

#[cfg(feature = "fs")]
/// A file of an Export-to, built and not yet written.
enum ExportContent {
    Text(String),
    Image(RgbaImage),
}

#[cfg(feature = "fs")]
/// Export the Figure under a chosen name: write the checked `formats` into `dest_folder` as
/// `<base_name>.json`, `<base_name>.csv` (in `layout`) and `<base_name>.overlay.png`, replacing
/// files of those names (list them first with [`plan_export_to`] and ask). The content is that of
/// [`export_wpd`], [`export_csv`] and [`render_overlay`], byte for byte what [`save_export`],
/// [`export_all`] and [`crate::save_overlay`] write. `figure_folder` is the folder of the
/// Figure's image copy (see [`crate::ProjectFile::figure_folder`]), read for the Overlay only.
///
/// Nothing is written when the input is refused (see [`plan_export_to`]) or when a format cannot
/// be produced (uncalibrated Figure, unreadable image): every file is built before the first is
/// written. Returns the plan: the written paths and, in `clashes`, those that were replaced.
pub fn export_to(
    figure: &Figure,
    figure_folder: &Path,
    dest_folder: &Path,
    base_name: &str,
    formats: ExportFormats,
    layout: CsvLayout,
) -> Result<ExportToPlan, ExportToError> {
    let plan = plan_export_to(dest_folder, base_name, formats)?;
    let mut files: Vec<(&Path, ExportContent)> = Vec::new();
    for (format, path) in &plan.targets {
        let content = match format {
            ExportFormat::Json => ExportContent::Text(export_wpd(figure)?),
            ExportFormat::Csv => ExportContent::Text(export_csv(figure, layout)?),
            ExportFormat::Overlay => ExportContent::Image(
                render_saved_overlay(figure, figure_folder).map_err(ExportToError::Image)?,
            ),
        };
        files.push((path, content));
    }
    for (path, content) in files {
        match content {
            ExportContent::Text(text) => fs::write(path, text).map_err(ExportError::Io)?,
            ExportContent::Image(overlay) => {
                write_overlay_png(&overlay, path).map_err(ExportToError::Image)?
            }
        }
    }
    Ok(plan)
}

/// Why a Figure was left out of [`export_all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// The Calibration is incomplete or invalid.
    Uncalibrated,
    /// No Dataset holds a Point.
    NoPoints,
    /// The image copy is missing or does not decode.
    ImageMissing,
    /// The Export itself was refused or could not be written (text of the error).
    Failed(String),
}

impl fmt::Display for SkipReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uncalibrated => write!(f, "not calibrated"),
            Self::NoPoints => write!(f, "no points"),
            Self::ImageMissing => write!(f, "image missing"),
            Self::Failed(e) => write!(f, "{e}"),
        }
    }
}

/// What [`export_all`] did.
#[cfg(feature = "fs")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportAllReport {
    /// Every file written, in Figure order (JSON, CSV, Overlay of each Figure).
    pub written: Vec<PathBuf>,
    /// The Figures left out: slug and reason.
    pub skipped: Vec<(String, SkipReason)>,
}

/// The files of every Figure [`export_all_bytes`] could export, in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportAllBytes {
    /// Each file by name (`<name>.json`, `<name>.csv`, `<name>.overlay.png`) with its bytes, in
    /// Figure order (JSON, CSV, Overlay of each Figure).
    pub files: Vec<(String, Vec<u8>)>,
    /// The Figures left out: slug and reason.
    pub skipped: Vec<(String, SkipReason)>,
}

/// The three files of one Figure's Export under `name`, as [`export_all`] writes them: the
/// Export (`<name>.json`, see [`export_wpd`]), the CSV (`<name>.csv`, in `layout`, see
/// [`export_csv`]) and the Overlay of `image`, the Figure's image copy
/// (`<name>.overlay.png`, see [`render_overlay`]), each with its bytes.
pub fn export_figure_bytes(
    figure: &Figure,
    image: &RgbaImage,
    name: &str,
    layout: CsvLayout,
) -> Result<Vec<(String, Vec<u8>)>, ExportError> {
    let json = export_wpd(figure)?;
    let csv = export_csv(figure, layout)?;
    let overlay = overlay_png_bytes(&render_overlay(figure, image))
        .map_err(|e| ExportError::Io(io::Error::other(e.to_string())))?;
    Ok(vec![
        (format!("{name}.json"), json.into_bytes()),
        (format!("{name}.csv"), csv.into_bytes()),
        (format!("{name}.overlay.png"), overlay),
    ])
}

/// [`export_all`] in memory: the files of every calibrated Figure with Points, as
/// [`export_figure_bytes`] makes them, named as [`export_all`] names them (`<name>` is
/// [`export_name`], with `-2`, `-3`... added when an earlier Figure took it). The image of each
/// Figure is read from `files`, the map of [`crate::Project::from_bytes`] (a format-1 Project
/// holds it at the top, under its own name). A Figure that cannot be exported is reported in
/// `skipped`.
pub fn export_all_bytes(
    project: &Project,
    files: &BTreeMap<String, Vec<u8>>,
    layout: CsvLayout,
) -> ExportAllBytes {
    export_all_with(project, layout, &mut |figure| {
        let bytes = files
            .get(&figure.image_key())
            .or_else(|| files.get(&figure.image_file))?;
        Some(figure.decode_image(bytes).ok()?.to_rgba8())
    })
}

/// The files of [`export_all_bytes`], with the image of each Figure given by `image_of` (`None`
/// when it is missing or does not decode).
fn export_all_with(
    project: &Project,
    layout: CsvLayout,
    image_of: &mut dyn FnMut(&Figure) -> Option<RgbaImage>,
) -> ExportAllBytes {
    let mut out = ExportAllBytes::default();
    let mut taken: HashSet<String> = HashSet::new();
    for figure in &project.figures {
        let mut skip = |why| out.skipped.push((figure.slug.clone(), why));
        if figure.calibration.to_value(0.0, 0.0).is_err() {
            skip(SkipReason::Uncalibrated);
            continue;
        }
        if figure.datasets.iter().all(|d| d.points.is_empty()) {
            skip(SkipReason::NoPoints);
            continue;
        }
        let Some(image) = image_of(figure) else {
            skip(SkipReason::ImageMissing);
            continue;
        };
        let base = export_name(figure);
        let name = std::iter::once(base.clone())
            .chain((2..).map(|i| format!("{base}-{i}")))
            .find(|n| !taken.contains(n))
            .expect("an unbounded sequence has a free name");
        match export_figure_bytes(figure, &image, &name, layout) {
            Ok(files) => {
                taken.insert(name);
                out.files.extend(files);
            }
            Err(e) => skip(SkipReason::Failed(e.to_string())),
        }
    }
    out
}

/// What [`export_all_zip`] made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportAllZip {
    /// The zip: every file of [`export_all_bytes`] at its top level, by its name.
    pub zip: Vec<u8>,
    /// The names of the files in the zip, in the order [`export_all_bytes`] makes them.
    pub names: Vec<String>,
    /// The Figures left out: slug and reason.
    pub skipped: Vec<(String, SkipReason)>,
}

/// The name the zip of [`export_all_zip`] is offered under: `<project>-exports.zip`.
pub fn export_all_zip_name(project_name: &str) -> String {
    format!("{project_name}-exports.zip")
}

/// [`export_all_bytes`] as one zip, for a page that cannot write a folder: the files of every
/// calibrated Figure with Points, at the top level of the zip (no folder), deflated and
/// deterministic (the same files give the same bytes). With no file to write the zip is empty
/// (`names` is empty and `skipped` says why).
pub fn export_all_zip(
    project: &Project,
    files: &BTreeMap<String, Vec<u8>>,
    layout: CsvLayout,
) -> Result<ExportAllZip, ExportError> {
    use std::io::Write;
    let built = export_all_bytes(project, files, layout);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut writer = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    let mut names = Vec::new();
    for (name, bytes) in &built.files {
        writer
            .start_file(name.as_str(), options)
            .map_err(|e| ExportError::Io(io::Error::other(e.to_string())))?;
        writer.write_all(bytes)?;
        names.push(name.clone());
    }
    let zip = writer
        .finish()
        .map_err(|e| ExportError::Io(io::Error::other(e.to_string())))?
        .into_inner();
    Ok(ExportAllZip {
        zip,
        names,
        skipped: built.skipped,
    })
}

/// Export every calibrated Figure with Points into `out_folder` (created if missing): for each,
/// `<name>.json`, `<name>.csv` (in `layout`) and `<name>.overlay.png`, where `<name>` is
/// [`export_name`], with `-2`, `-3`... added when an earlier Figure took it. The image of each
/// Figure is read from its folder under `project_folder` (see [`crate::ProjectFile::figure_folder`];
/// a format-1 folder, with no `figures/` folder for the Figure, holds it in `project_folder`
/// itself). A Figure that cannot be exported is reported in `skipped`, not an error. The files
/// are those of [`export_all_bytes`].
#[cfg(feature = "fs")]
pub fn export_all(
    project: &Project,
    project_folder: &Path,
    out_folder: &Path,
    layout: CsvLayout,
) -> Result<ExportAllReport, ExportError> {
    let built = export_all_with(project, layout, &mut |figure| {
        let mut folder = figure.folder(project_folder);
        if !folder.is_dir() {
            folder = project_folder.to_path_buf();
        }
        Some(figure.load_image(&folder).ok()?.to_rgba8())
    });
    let mut report = ExportAllReport {
        written: Vec::new(),
        skipped: built.skipped,
    };
    if !built.files.is_empty() {
        fs::create_dir_all(out_folder)?;
    }
    for (name, bytes) in built.files {
        let path = out_folder.join(name);
        fs::write(&path, bytes)?;
        report.written.push(path);
    }
    Ok(report)
}

/// The arguments of `literarthur digitise` for this Figure's Export at `export_path`, starting
/// with `literarthur`, `digitise`: the paper (`<paper>` when unset), the file, then one option per
/// metadata field that is set (`--page`, `--type`, `--x`, `--x-unit`, `--y-unit`, `--figure`,
/// `--source`, `--note`, `--snap-x`…). A blank text field counts as unset. A value starting with
/// `-` goes in one `--name=value` argument, so it is not read as an option.
pub fn digitise_args(figure: &Figure, export_path: &Path) -> Vec<String> {
    let m = &figure.metadata;
    let mut args = vec![
        "literarthur".to_string(),
        "digitise".to_string(),
        text(&m.paper).unwrap_or("<paper>").to_string(),
        export_path.to_string_lossy().into_owned(),
    ];
    let mut opt = |name: &str, value: Option<String>| {
        if let Some(v) = value {
            if v.starts_with('-') {
                args.push(format!("--{name}={v}"));
            } else {
                args.push(format!("--{name}"));
                args.push(v);
            }
        }
    };
    opt("page", m.page.map(|p| p.to_string()));
    opt("type", m.record_type.map(|t| t.as_str().to_string()));
    opt("x", m.x_condition.map(|c| c.as_str().to_string()));
    opt("x-unit", text(&m.x_unit).map(str::to_string));
    opt("y-unit", text(&m.y_unit).map(str::to_string));
    opt("figure", text(&m.figure).map(str::to_string));
    opt("source", m.source.map(|s| s.as_str().to_string()));
    opt("note", text(&m.note).map(str::to_string));
    for x in &m.snap_x {
        opt("snap-x", Some(x.to_string()));
    }
    args
}

/// A text field, `None` when unset or blank.
fn text(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.trim().is_empty())
}

/// [`digitise_args`] as one line to paste into a POSIX shell or PowerShell (see [`shell_quote`]).
pub fn digitise_command(figure: &Figure, export_path: &Path) -> String {
    digitise_args(figure, export_path)
        .iter()
        .map(|a| shell_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An argument as a POSIX shell and PowerShell both read it: bare when it holds only
/// `A-Za-z0-9 _ . / \ : + - =`; else in single quotes; holding a single quote (`'`, or one of the
/// curly ones PowerShell also reads as quotes, U+2018 to U+201B), in double quotes when nothing in
/// it is special there (`" $ \` \ !`, and the curly double quotes U+201C to U+201E); else POSIX
/// quoting (`'\''`), which PowerShell does not read.
pub fn shell_quote(arg: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_./\\:+-=".contains(c);
    if !arg.is_empty() && arg.chars().all(safe) {
        return arg.to_string();
    }
    let single_quote = |c: char| c == '\'' || ('\u{2018}'..='\u{201B}').contains(&c);
    if !arg.chars().any(single_quote) {
        return format!("'{arg}'");
    }
    let special = |c: char| "\"$`\\!".contains(c) || ('\u{201C}'..='\u{201E}').contains(&c);
    if !arg.chars().any(special) {
        return format!("\"{arg}\"");
    }
    format!("'{}'", arg.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_all_zip_holds_the_files_of_export_all_bytes_at_its_top_level() {
        use std::io::Read;
        let mut figure = figure();
        figure.slug = "fig-a".to_string();
        let mut project = Project::new("p");
        project.figures = vec![figure.clone()];
        let mut second = Figure::new("fig-b"); // not calibrated: left out
        second.slug = "fig-b".to_string();
        project.figures.push(second);
        let mut img = image::RgbaImage::new(40, 30);
        img.pixels_mut()
            .for_each(|p| *p = image::Rgba([255, 255, 255, 255]));
        let mut png = Vec::new();
        img.write_to(&mut io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let files: BTreeMap<String, Vec<u8>> = project
            .figures
            .iter()
            .map(|f| (f.image_key(), png.clone()))
            .collect();
        let direct = export_all_bytes(&project, &files, CsvLayout::Long);
        assert_eq!(direct.files.len(), 3);
        let out = export_all_zip(&project, &files, CsvLayout::Long).unwrap();
        assert_eq!(out.skipped, direct.skipped);
        assert_eq!(out.skipped.len(), 1);
        let again = export_all_zip(&project, &files, CsvLayout::Long).unwrap();
        assert_eq!(out, again, "the zip is deterministic");
        let mut archive = zip::ZipArchive::new(io::Cursor::new(out.zip.clone())).unwrap();
        assert_eq!(archive.len(), 3);
        for (name, bytes) in &direct.files {
            assert!(!name.contains('/'));
            let mut entry = archive.by_name(name).unwrap();
            let mut read = Vec::new();
            entry.read_to_end(&mut read).unwrap();
            assert!(read == *bytes, "{name}");
        }
        assert_eq!(
            out.names,
            direct.files.iter().map(|f| f.0.clone()).collect::<Vec<_>>()
        );
        // Nothing to export: an empty zip, and the reason.
        let none = export_all_zip(&project, &BTreeMap::new(), CsvLayout::Long).unwrap();
        assert!(none.names.is_empty());
        assert_eq!(none.skipped.len(), 2);
        assert_eq!(export_all_zip_name("p"), "p-exports.zip");
    }

    #[test]
    fn export_name_re_slugs_a_figure_slug_read_from_a_file() {
        let mut figure = Figure::new("x");
        figure.slug = "../My Fig".to_string();
        assert_eq!(export_name(&figure), "my-fig");
    }
    use crate::calibration::{CalibrationPoint, CalibrationSlot::*};
    use crate::metadata::{RecordType, Source, XCondition};
    #[cfg(feature = "fs")]
    use crate::project::Project;
    use serde_json::Value;

    fn cp(px: f64, py: f64, value: f64) -> CalibrationPoint {
        CalibrationPoint { px, py, value }
    }

    /// X linear: pixel 100 -> 0, 500 -> 100; Y log10: pixel 400 -> 0.01, 100 -> 10.
    fn figure() -> Figure {
        let mut p = Figure::new("my-fig");
        let c = &mut p.calibration;
        c.set_y_scale(AxisScale::Log10).unwrap();
        c.set_point(X1, cp(100.0, 420.0, 0.0)).unwrap();
        c.set_point(X2, cp(500.0, 420.0, 100.0)).unwrap();
        c.set_point(Y1, cp(80.0, 400.0, 0.01)).unwrap();
        c.set_point(Y2, cp(80.0, 100.0, 10.0)).unwrap();
        let oh = p.add_dataset("OH").unwrap();
        p.add_point(oh, 300.0, 200.0).unwrap(); // (50, 1)
        p.add_point(oh, 150.5, 250.25).unwrap();
        p.add_point(oh, 300.0, 300.0).unwrap(); // tie on x = 50, picked later
        p.add_dataset("empty").unwrap();
        let h = p.add_dataset("H2O2 \"q\"").unwrap();
        p.add_point(h, 420.3, 130.7).unwrap();
        p
    }

    #[test]
    fn rounds_to_six_significant_digits_as_floats() {
        let cases = [
            (10.0, "10.0"),
            (0.0, "0.0"),
            (-0.0, "0.0"),
            (1.0, "1.0"),
            (-3.0, "-3.0"),
            (0.1234567, "0.123457"),
            (1.5e-7, "1.5e-07"),
            (1.23456789e-5, "1.23457e-05"),
            (0.0001, "0.0001"),
            (123456.7, "123457.0"),
            (1234567.0, "1234570.0"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (-2.5e300, "-2.5e+300"),
            (99.999996, "100.0"),
            (0.30000000000000004, "0.3"),
            (5e-324, "5e-324"),
        ];
        for (x, want) in cases {
            assert_eq!(format_value(x), want, "{x:e}");
            // Always a JSON float, and stable when re-read.
            let v: Value = serde_json::from_str(want).unwrap();
            assert!(v.is_f64(), "{want} parses as a float");
            assert_eq!(format_value(v.as_f64().unwrap()), want);
        }
    }

    #[test]
    fn non_finite_numbers_do_not_panic() {
        assert_eq!(format_value(f64::NAN), "NaN");
        assert_eq!(format_value(f64::INFINITY), "inf");
        assert!(round_significant(f64::NEG_INFINITY).is_infinite());
    }

    #[test]
    fn rounding_is_idempotent() {
        let mut x = 1.234_567_891e-12;
        while x < 1e14 {
            let r = round_significant(x);
            assert_eq!(round_significant(r), r);
            assert!(((r - x) / x).abs() <= 5e-6, "{x} {r}");
            x *= 7.3;
        }
    }

    #[test]
    fn trace_zones_and_trace_settings_do_not_reach_the_export() {
        use crate::project::{ZoneMode, ZoneShape, ZoneStamp};
        let plain = export_wpd(&figure()).unwrap();
        let mut p = figure();
        p.add_zone(
            0,
            ZoneStamp {
                mode: ZoneMode::Include,
                shape: ZoneShape::Circle {
                    cx: 300.0,
                    cy: 200.0,
                    radius: 20.0,
                },
            },
        )
        .unwrap();
        p.set_trace_settings(0, None, Some(15.0)).unwrap();
        assert_eq!(export_wpd(&p).unwrap(), plain);
    }

    #[test]
    fn export_has_the_wpd_shape() {
        let text = export_wpd(&figure()).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["version"], serde_json::json!([4, 2]));
        let axes = v["axesColl"].as_array().unwrap();
        assert_eq!(axes.len(), 1);
        let a = &axes[0];
        assert_eq!(a["type"], "XYAxes");
        assert_eq!(a["name"], "XY");
        assert_eq!(a["isLogX"], false);
        assert_eq!(a["isLogY"], true);
        let cps = a["calibrationPoints"].as_array().unwrap();
        assert_eq!(cps.len(), 4);
        for c in cps {
            for k in ["px", "py", "dx", "dy"] {
                assert!(c[k].is_f64(), "{k} in {c}");
            }
        }
        assert_eq!(cps[1]["px"].as_f64(), Some(500.0));
        assert_eq!(cps[1]["dx"].as_f64(), Some(100.0));
        assert_eq!(cps[3]["py"].as_f64(), Some(100.0));
        assert_eq!(cps[3]["dy"].as_f64(), Some(10.0));

        let ds = v["datasetColl"].as_array().unwrap();
        let names: Vec<&str> = ds.iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["OH", "H2O2 \"q\""], "the empty dataset is left out");
        for d in ds {
            assert_eq!(d["axesName"], "XY");
            for p in d["data"].as_array().unwrap() {
                assert!(p["x"].is_f64() && p["y"].is_f64());
                let value = p["value"].as_array().unwrap();
                assert_eq!(value.len(), 2);
                assert!(value.iter().all(Value::is_f64), "floats only: {p}");
            }
        }
        // Sorted by x, the tie at x = 50 in pick order (y = 1 picked before y ~ 0.1).
        let oh: Vec<(f64, f64)> = ds[0]["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["value"][0].as_f64().unwrap(),
                    p["value"][1].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(oh.len(), 3);
        assert_eq!(oh[0].0, 12.625);
        assert_eq!(oh[1], (50.0, 1.0));
        assert_eq!(oh[2].0, 50.0);
        assert_eq!(oh[2].1, round_significant(10f64.powf(-1.0)));
        assert!(text.contains("\"value\": [50.0, 1.0]"), "{text}");
        assert!(text.ends_with("}\n") && !text.contains('\r'));
    }

    #[test]
    fn export_no_rotation_follows_the_setting() {
        let mut p = figure();
        let text = export_wpd(&p).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["axesColl"][0]["noRotation"], true);
        assert!(text.contains("\"noRotation\": true,"));
        p.calibration.set_rotation_correction(true).unwrap();
        let text = export_wpd(&p).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["axesColl"][0]["noRotation"], false);
        assert!(text.contains("\"noRotation\": false,"));
        // The project is axis aligned, so the values do not change.
        let on = &v["datasetColl"][0]["data"][1]["value"];
        let off: Value = serde_json::from_str(&export_wpd(&figure()).unwrap()).unwrap();
        assert_eq!(on, &off["datasetColl"][0]["data"][1]["value"]);
    }

    #[test]
    fn shared_origin_export_is_unchanged_for_the_same_four_points() {
        let mut off = figure();
        // X1 and Y1 at one pixel, as a shared origin has them.
        off.calibration
            .set_point(Y1, cp(100.0, 420.0, 0.01))
            .unwrap();
        let mut on = off.clone();
        on.calibration.set_shared_origin(true).unwrap();
        assert!(on.calibration.shared_origin);
        assert_eq!(export_wpd(&on).unwrap(), export_wpd(&off).unwrap());
    }

    #[test]
    fn export_matches_the_project_values() {
        let p = figure();
        let v: Value = serde_json::from_str(&export_wpd(&p).unwrap()).unwrap();
        let first = &v["datasetColl"][0]["data"][0];
        let (x, y) = p.point_value(0, 1).unwrap();
        assert_eq!(first["value"][0].as_f64(), Some(round_significant(x)));
        assert_eq!(first["value"][1].as_f64(), Some(round_significant(y)));
        assert_eq!(first["x"].as_f64(), Some(150.5));
        assert_eq!(first["y"].as_f64(), Some(250.25));
    }

    #[cfg(feature = "fs")]
    #[test]
    fn export_is_byte_identical_and_survives_save_and_open() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fig.png");
        image::RgbImage::new(4, 4).save(&src).unwrap();
        let (mut project, folder) = Project::create(&src, tmp.path()).unwrap();
        let q = figure();
        let p = &mut project.figures[0];
        p.calibration = q.calibration.clone();
        p.datasets = q.datasets.clone();
        // Awkward pixels: binary fractions and long decimals.
        p.add_point(0, 0.1 + 0.2, 1.0 / 3.0 + 200.0).unwrap();
        p.add_point(0, 123.456_789_012_345_6, 333.333_333_333_333_3)
            .unwrap();
        let first = export_wpd(p).unwrap();
        assert_eq!(export_wpd(p).unwrap(), first);
        project.save(&folder).unwrap();
        let reopened = Project::open(&folder).unwrap();
        assert_eq!(reopened, project);
        assert_eq!(export_wpd(&reopened.figures[0]).unwrap(), first);
        let figure_folder = reopened.figures[0].folder(&folder);
        let path = save_export(&reopened.figures[0], &figure_folder).unwrap();
        assert_eq!(path, folder.join("figures/fig/fig.json"));
        assert_eq!(fs::read_to_string(&path).unwrap(), first);
    }

    #[test]
    fn export_order_sorts_by_rounded_x_ties_in_pick_order() {
        // 1.0000001 and 1.0 round to the same x: a tie, kept in pick order.
        let values = [(3.0, 0.0), (1.0000001, 1.0), (-2.0, 2.0), (1.0, 3.0)];
        assert_eq!(export_order(&values), [2, 1, 3, 0]);
        assert!(export_order(&[]).is_empty());
        // The Export lists every Dataset in this order.
        let p = figure();
        let text = export_wpd(&p).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let exported: Vec<f64> = v["datasetColl"][0]["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["x"].as_f64().unwrap())
            .collect();
        let values = p.dataset_values(0).unwrap();
        let ordered: Vec<f64> = export_order(&values)
            .iter()
            .map(|&i| round_significant(p.datasets[0].points[i].px))
            .collect();
        assert_eq!(exported, ordered);
    }

    #[test]
    fn export_needs_a_complete_calibration() {
        let mut p = figure();
        p.calibration.clear_point(Y2);
        assert!(matches!(
            export_wpd(&p),
            Err(ExportError::Calibration(CalibrationError::Incomplete))
        ));
        let mut p = figure();
        p.calibration.x2 = p.calibration.x1; // hand-edited project file
        assert!(matches!(
            export_wpd(&p),
            Err(ExportError::Calibration(CalibrationError::SamePixel))
        ));
        let e = export_wpd(&Figure::new("x")).unwrap_err();
        assert!(e.to_string().contains("incomplete"), "{e}");
    }

    #[test]
    fn export_writes_the_wpd_colour_of_each_dataset() {
        let mut p = figure();
        p.set_dataset_colour(0, [1, 2, 3]).unwrap();
        let v: Value = serde_json::from_str(&export_wpd(&p).unwrap()).unwrap();
        let ds = v["datasetColl"].as_array().unwrap();
        assert_eq!(ds[0]["colorRGB"], serde_json::json!([1, 2, 3, 255]));
        // The second exported Dataset is Dataset 2 of the Project (index 1 is empty).
        let [r, g, b] = p.colour_of(2);
        assert_eq!(ds[1]["colorRGB"], serde_json::json!([r, g, b, 255]));
    }

    #[test]
    fn export_without_points_has_an_empty_dataset_list() {
        let mut p = figure();
        p.datasets.clear();
        let v: Value = serde_json::from_str(&export_wpd(&p).unwrap()).unwrap();
        assert_eq!(v["datasetColl"], serde_json::json!([]));
        assert_eq!(v["axesColl"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn export_refuses_values_it_cannot_write() {
        let mut p = figure();
        p.add_point(0, 300.0, -1e6).unwrap(); // 10^(3333) overflows on the log axis
        assert!(matches!(
            export_wpd(&p),
            Err(ExportError::NotFinite { ref dataset, point: 3 }) if dataset == "OH"
        ));
        let mut p = figure();
        p.datasets[2].name = "OH".into(); // hand-edited duplicate
        assert!(matches!(export_wpd(&p), Err(ExportError::DatasetName(n)) if n == "OH"));
        let mut p = figure();
        p.datasets[0].name = " ".into();
        assert!(matches!(export_wpd(&p), Err(ExportError::DatasetName(_))));
        // A duplicate name on an empty (left out) dataset does not matter.
        let mut p = figure();
        p.datasets[1].name = "OH".into();
        assert!(export_wpd(&p).is_ok());
    }

    #[test]
    fn slug_and_export_name() {
        assert_eq!(slug("Fig. 35"), "fig-35");
        assert_eq!(slug("  Figure 3(b) – inset "), "figure-3-b-inset");
        assert_eq!(slug("Fig.S2a"), "fig-s2a");
        assert_eq!(slug("..."), "");
        let mut p = Figure::new("my-scan-2");
        assert_eq!(export_name(&p), "my-scan-2");
        p.metadata.figure = Some("Fig. 35".into());
        assert_eq!(export_name(&p), "fig-35");
        assert_eq!(export_file_name(&p), "fig-35.json");
    }

    #[test]
    fn the_export_name_is_the_slug_of_the_metadata_figure_over_the_figure_slug() {
        let mut p = Figure::new("scan-2");
        p.metadata.figure = Some("Fig. 35".into());
        assert_eq!(export_name(&p), "fig-35");
        assert_eq!(export_file_name(&p), "fig-35.json");
        // Also when the Figure has no slug.
        p.slug = String::new();
        assert_eq!(export_name(&p), "fig-35");
    }

    #[test]
    fn without_a_usable_metadata_figure_the_export_name_is_the_figure_slug_then_export() {
        let mut p = Figure::new("scan-2");
        assert_eq!(export_name(&p), "scan-2");
        assert_eq!(export_file_name(&p), "scan-2.json");
        // A figure name with no letter or digit counts as none.
        for figure in ["", " ", " – ", "..."] {
            p.metadata.figure = Some(figure.into());
            assert_eq!(export_name(&p), "scan-2", "{figure:?}");
        }
        // Neither a figure name nor a slug: `export`.
        p.slug = String::new();
        assert_eq!(export_name(&p), "export");
        p.metadata.figure = None;
        assert_eq!(export_file_name(&p), "export.json");
        assert_eq!(export_file_name(&Figure::default()), "export.json");
    }

    #[test]
    fn an_export_never_takes_the_name_of_a_project_file() {
        let mut p = Figure::new("figure");
        assert_eq!(export_file_name(&p), "figure-export.json");
        assert_eq!(crate::overlay_file_name(&p), "figure-export.overlay.png");
        p.slug = "project".into();
        assert_eq!(export_file_name(&p), "project-export.json");
        p.metadata.figure = Some("Figure".into());
        assert_eq!(export_name(&p), "figure-export");
        // Only the exact names: others keep theirs.
        for (figure, name) in [("Figure 1", "figure-1"), ("Project B", "project-b")] {
            p.metadata.figure = Some(figure.into());
            assert_eq!(export_name(&p), name);
        }
    }

    #[cfg(feature = "fs")]
    #[test]
    fn a_format_1_project_keeps_the_file_names_of_its_old_project_name() {
        // What the Project name alone gave before Figures: its slug, else `export`.
        fn old_name(name: &str, figure: Option<&str>) -> String {
            figure
                .map(slug)
                .filter(|s| !s.is_empty())
                .or_else(|| Some(slug(name)).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "export".to_string())
        }
        let tmp = tempfile::tempdir().unwrap();
        for (i, (name, figure)) in [
            ("My Scan 2", None),
            ("My Scan 2", Some("Fig. 35")),
            ("My Scan 2", Some(" – ")),
            ("fig", None),
            ("Fig. 7 (b)", None),
        ]
        .into_iter()
        .enumerate()
        {
            let folder = tmp.path().join(format!("p{i}.digiplot"));
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("image.png"), b"").unwrap();
            let mut text = format!(
                "{{\n  \"format_version\": 1,\n  \"name\": {},\n  \"image_file\": \"image.png\"",
                json_string(name)
            );
            if let Some(f) = figure {
                text.push_str(&format!(
                    ",\n  \"metadata\": {{\"figure\": {}}}",
                    json_string(f)
                ));
            }
            text.push_str("\n}\n");
            fs::write(folder.join("project.json"), text).unwrap();
            let project = Project::open(&folder).unwrap();
            assert_eq!(project.name, name);
            assert_eq!(
                export_name(&project.figures[0]),
                old_name(name, figure),
                "{name} {figure:?}"
            );
            assert_eq!(
                export_file_name(&project.figures[0]),
                format!("{}.json", old_name(name, figure))
            );
        }
    }

    #[test]
    fn digitise_command_uses_the_metadata_that_is_set() {
        let mut p = Figure::new("fig");
        let path = Path::new("out/fig-35.json");
        assert_eq!(
            digitise_command(&p, path),
            "literarthur digitise '<paper>' out/fig-35.json"
        );
        let m = &mut p.metadata;
        m.paper = Some("Smith_2020".into());
        m.page = Some(7);
        m.source = Some(Source::Si);
        m.figure = Some("Fig. 35".into());
        m.record_type = Some(RecordType::Gvalue);
        m.x_condition = Some(XCondition::DoseRate);
        m.x_unit = Some("Gy/s".into());
        m.y_unit = Some("molecules/100 eV".into());
        m.note = Some("read-off ±2 %, Smith's fit".into());
        m.snap_x = vec![1.0, 0.5, -2.0];
        assert_eq!(
            digitise_command(&p, Path::new("D:\\a b\\fig-35.json")),
            "literarthur digitise Smith_2020 'D:\\a b\\fig-35.json' --page 7 --type gvalue \
             --x dose_rate --x-unit Gy/s --y-unit 'molecules/100 eV' --figure 'Fig. 35' \
             --source si --note \"read-off ±2 %, Smith's fit\" --snap-x 1 --snap-x 0.5 \
             --snap-x=-2"
        );
        p.metadata.note = Some("-5 % systematic".into());
        assert!(
            digitise_args(&p, path).contains(&"--note=-5 % systematic".to_string()),
            "a value starting with - is joined to its option"
        );
        let m = &mut p.metadata;
        m.x_unit = Some("  ".into());
        m.note = None;
        m.snap_x.clear();
        let args = digitise_args(&p, path);
        assert!(!args.contains(&"--x-unit".to_string()) && !args.contains(&"--note".into()));
        assert_eq!(
            args[..4],
            ["literarthur", "digitise", "Smith_2020", "out/fig-35.json"]
        );
    }

    #[test]
    fn shell_quoting() {
        assert_eq!(shell_quote("Gy/s"), "Gy/s");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("$x"), "'$x'");
        assert_eq!(shell_quote("it's"), "\"it's\"");
        assert_eq!(shell_quote("it's $5"), "'it'\\''s $5'");
        assert_eq!(shell_quote("--snap-x=-2"), "--snap-x=-2");
        assert_eq!(shell_quote("Smith\u{2019}s fit"), "\"Smith\u{2019}s fit\"");
        assert_eq!(shell_quote("\u{201C}a\u{201D}"), "'\u{201C}a\u{201D}'");
    }

    #[test]
    fn csv_long_layout_follows_the_export_order() {
        let csv = export_csv(&figure(), CsvLayout::Long).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "dataset,x,y");
        // OH: x 10.0 (150.5 -> 8.8125 ...) sorted by x, tie in pick order; no row for `empty`.
        assert_eq!(lines.len(), 1 + 3 + 1);
        assert!(lines[1].starts_with("OH,"));
        assert!(lines[2].starts_with("OH,50.0,"));
        assert!(lines[3].starts_with("OH,50.0,"));
        assert!(csv.ends_with('\n'));
        assert!(!csv.contains("empty"));
    }

    #[test]
    fn csv_quotes_a_name_with_a_comma_or_quote() {
        let csv = export_csv(&figure(), CsvLayout::Long).unwrap();
        assert!(csv.contains("\"H2O2 \"\"q\"\"\","));
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(
            csv_field(
                "l1
l2"
            ),
            "\"l1
l2\""
        );
    }

    #[test]
    fn csv_wpd_layout_puts_the_datasets_side_by_side() {
        let csv = export_csv(&figure(), CsvLayout::Wpd).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "OH,,\"H2O2 \"\"q\"\"\",");
        assert_eq!(lines[1], "X,Y,X,Y");
        assert_eq!(lines.len(), 2 + 3);
        // The shorter Dataset leaves empty cells.
        assert!(lines[3].ends_with(",,"));
        assert!(lines[2].split(',').count() == 4, "{}", lines[2]);
    }

    #[test]
    fn csv_of_a_figure_with_only_empty_datasets_is_a_header() {
        let mut f = figure();
        for d in &mut f.datasets {
            d.points.clear();
        }
        assert_eq!(export_csv(&f, CsvLayout::Long).unwrap(), "dataset,x,y\n");
        assert_eq!(export_csv(&f, CsvLayout::Wpd).unwrap(), "\n\n");
    }

    #[test]
    fn csv_refuses_an_uncalibrated_figure_like_the_json() {
        let f = Figure::new("a");
        let json = export_wpd(&f).unwrap_err().to_string();
        let csv = export_csv(&f, CsvLayout::Long).unwrap_err().to_string();
        assert_eq!(json, csv);
    }

    #[cfg(feature = "fs")]
    fn save_png(folder: &Path, w: u32, h: u32) {
        fs::create_dir_all(folder).unwrap();
        image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]))
            .save(folder.join("image.png"))
            .unwrap();
    }

    #[cfg(feature = "fs")]
    fn with_image(mut f: Figure, slug: &str, name: Option<&str>) -> Figure {
        f.slug = slug.to_string();
        f.image_file = "image.png".to_string();
        f.metadata.figure = name.map(str::to_string);
        f
    }

    #[cfg(feature = "fs")]
    #[test]
    fn export_all_writes_each_figure_and_suffixes_clashes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        let out = dir.path().join("out");
        let a = with_image(figure(), "a", Some("Fig 1"));
        let b = with_image(figure(), "b", Some("fig-1"));
        let mut project = Project::from_figure("p", a);
        project.add_figure(b).unwrap();
        for f in &project.figures {
            save_png(&f.folder(&root), 600, 500);
        }
        let report = export_all(&project, &root, &out, CsvLayout::Long).unwrap();
        assert!(report.skipped.is_empty());
        let names: Vec<String> = report
            .written
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "fig-1.json",
                "fig-1.csv",
                "fig-1.overlay.png",
                "fig-1-2.json",
                "fig-1-2.csv",
                "fig-1-2.overlay.png"
            ]
        );
        assert!(report.written.iter().all(|p| p.is_file()));
        assert_eq!(
            fs::read_to_string(out.join("fig-1.json")).unwrap(),
            export_wpd(&project.figures[0]).unwrap()
        );
    }

    #[cfg(feature = "fs")]
    #[test]
    fn export_all_reports_skipped_figures() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        let out = dir.path().join("out");
        let ok = with_image(figure(), "ok", None);
        let uncal = with_image(Figure::new("uncal"), "uncal", None);
        let mut nopts = with_image(figure(), "nopts", None);
        for d in &mut nopts.datasets {
            d.points.clear();
        }
        let noimg = with_image(figure(), "noimg", None);
        let mut project = Project::from_figure("p", ok);
        for f in [uncal, nopts, noimg] {
            project.add_figure(f).unwrap();
        }
        for f in project.figures.iter().take(3) {
            save_png(&f.folder(&root), 600, 500);
        }
        let report = export_all(&project, &root, &out, CsvLayout::Wpd).unwrap();
        assert_eq!(report.written.len(), 3);
        assert_eq!(
            report.skipped,
            [
                ("uncal".to_string(), SkipReason::Uncalibrated),
                ("nopts".to_string(), SkipReason::NoPoints),
                ("noimg".to_string(), SkipReason::ImageMissing),
            ]
        );
    }

    #[cfg(feature = "fs")]
    fn figure_with_image(root: &Path) -> (Figure, PathBuf) {
        let f = with_image(figure(), "fig", Some("Fig 1"));
        let folder = f.folder(root);
        save_png(&folder, 600, 500);
        (f, folder)
    }

    #[cfg(feature = "fs")]
    fn file_names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[cfg(feature = "fs")]
    #[test]
    fn export_to_writes_the_checked_formats_byte_identical_to_the_project_export() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        let (f, folder) = figure_with_image(&root);
        let dest = dir.path().join("dest");
        fs::create_dir(&dest).unwrap();

        for layout in [CsvLayout::Long, CsvLayout::Wpd] {
            // The in-Project files.
            let json = save_export(&f, &folder).unwrap();
            let overlay = crate::overlay::save_overlay(&f, &folder).unwrap();
            let csv = export_csv(&f, layout).unwrap();
            assert_eq!(json.file_name().unwrap(), "fig-1.json");
            assert_eq!(overlay.file_name().unwrap(), "fig-1.overlay.png");

            let done = export_to(&f, &folder, &dest, "mine", ExportFormats::ALL, layout).unwrap();
            assert_eq!(
                done.paths(),
                [
                    dest.join("mine.json"),
                    dest.join("mine.csv"),
                    dest.join("mine.overlay.png")
                ]
            );
            assert_eq!(
                fs::read(dest.join("mine.json")).unwrap(),
                fs::read(&json).unwrap()
            );
            assert_eq!(fs::read(dest.join("mine.csv")).unwrap(), csv.into_bytes());
            assert_eq!(
                fs::read(dest.join("mine.overlay.png")).unwrap(),
                fs::read(&overlay).unwrap()
            );
        }
        // The second round replaced the first round's files, and listed them as clashes.
        let again = export_to(
            &f,
            &folder,
            &dest,
            "mine",
            ExportFormats::ALL,
            CsvLayout::Long,
        )
        .unwrap();
        assert_eq!(again.clashes, again.paths());
    }

    #[cfg(feature = "fs")]
    #[test]
    fn export_to_writes_only_the_checked_formats() {
        let dir = tempfile::tempdir().unwrap();
        let (f, folder) = figure_with_image(&dir.path().join("proj"));
        let dest = dir.path().join("dest");
        fs::create_dir(&dest).unwrap();
        let only = |json, csv, overlay| ExportFormats { json, csv, overlay };
        let done = export_to(
            &f,
            &folder,
            &dest,
            "x",
            only(false, true, false),
            CsvLayout::Long,
        )
        .unwrap();
        assert_eq!(done.paths(), [dest.join("x.csv")]);
        assert!(done.clashes.is_empty());
        assert_eq!(file_names(&dest), ["x.csv"]);
        // No image is read unless the Overlay is checked.
        export_to(
            &f,
            &dir.path().join("no-such-folder"),
            &dest,
            "y",
            only(true, false, false),
            CsvLayout::Long,
        )
        .unwrap();
        assert_eq!(file_names(&dest), ["x.csv", "y.json"]);
    }

    #[cfg(feature = "fs")]
    #[test]
    fn plan_lists_the_files_that_exist() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path();
        fs::write(dest.join("n.csv"), "old").unwrap();
        fs::write(dest.join("n.overlay.png"), "old").unwrap();
        fs::write(dest.join("other.json"), "old").unwrap();
        let plan = plan_export_to(dest, "n", ExportFormats::ALL).unwrap();
        assert_eq!(
            plan.paths(),
            [
                dest.join("n.json"),
                dest.join("n.csv"),
                dest.join("n.overlay.png")
            ]
        );
        assert_eq!(
            plan.clashes,
            [dest.join("n.csv"), dest.join("n.overlay.png")]
        );
        // An unchecked format never clashes.
        let csv_free = ExportFormats {
            json: true,
            ..ExportFormats::default()
        };
        assert!(
            plan_export_to(dest, "n", csv_free)
                .unwrap()
                .clashes
                .is_empty()
        );
        // Planning wrote nothing.
        assert_eq!(fs::read_dir(dest).unwrap().count(), 3);
    }

    #[test]
    fn base_names_are_validated() {
        for ok in [
            "fig-1",
            "My figure",
            "a.b",
            "fig_7 (copy)",
            "é",
            "com10",
            "figure-export",
            "CONSOLE",
        ] {
            assert_eq!(validate_base_name(ok), Ok(()), "{ok:?}");
        }
        let long = "x".repeat(201);
        let bad = [
            ("", BaseNameError::Empty),
            ("   ", BaseNameError::Empty),
            (" a", BaseNameError::OuterSpace),
            ("a ", BaseNameError::OuterSpace),
            ("a/b", BaseNameError::Separator),
            ("a\\b", BaseNameError::Separator),
            ("../x", BaseNameError::Separator),
            ("..", BaseNameError::ParentRef),
            ("a..b", BaseNameError::ParentRef),
            ("a.", BaseNameError::TrailingDot),
            (".", BaseNameError::TrailingDot),
            ("a<b", BaseNameError::InvalidChar('<')),
            ("a>b", BaseNameError::InvalidChar('>')),
            ("a:b", BaseNameError::InvalidChar(':')),
            ("a\"b", BaseNameError::InvalidChar('"')),
            ("a|b", BaseNameError::InvalidChar('|')),
            ("a?b", BaseNameError::InvalidChar('?')),
            ("a*b", BaseNameError::InvalidChar('*')),
            ("a\tb", BaseNameError::InvalidChar('\t')),
            ("a\nb", BaseNameError::InvalidChar('\n')),
            ("con", BaseNameError::DeviceName("con".into())),
            ("NUL", BaseNameError::DeviceName("NUL".into())),
            ("Com1.v2", BaseNameError::DeviceName("Com1".into())),
            ("lpt9", BaseNameError::DeviceName("lpt9".into())),
            ("figure", BaseNameError::ReservedName("figure".into())),
            ("Project", BaseNameError::ReservedName("project".into())),
            (long.as_str(), BaseNameError::TooLong),
        ];
        for (name, why) in bad {
            assert_eq!(validate_base_name(name), Err(why.clone()), "{name:?}");
            assert!(!why.to_string().is_empty());
        }
        assert_eq!(validate_base_name(&"x".repeat(200)), Ok(()));
    }

    #[cfg(feature = "fs")]
    #[test]
    fn refused_input_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (f, folder) = figure_with_image(&dir.path().join("proj"));
        let dest = dir.path().join("dest");
        fs::create_dir(&dest).unwrap();
        let run = |dest: &Path, base: &str, formats| {
            export_to(&f, &folder, dest, base, formats, CsvLayout::Long)
        };

        assert!(matches!(
            run(&dest, "", ExportFormats::ALL),
            Err(ExportToError::BaseName(BaseNameError::Empty))
        ));
        for base in ["a/b", "..", "a\\b", "a:b", "nul"] {
            assert!(
                matches!(
                    run(&dest, base, ExportFormats::ALL),
                    Err(ExportToError::BaseName(_))
                ),
                "{base}"
            );
        }
        assert!(matches!(
            run(&dest, "ok", ExportFormats::default()),
            Err(ExportToError::NoFormat)
        ));
        let missing = dir.path().join("missing");
        assert!(matches!(
            run(&missing, "ok", ExportFormats::ALL),
            Err(ExportToError::MissingFolder(p)) if p == missing
        ));
        assert!(!missing.exists());
        // A file is not a folder.
        let file = dir.path().join("afile");
        fs::write(&file, "x").unwrap();
        assert!(matches!(
            run(&file, "ok", ExportFormats::ALL),
            Err(ExportToError::MissingFolder(_))
        ));
        assert_eq!(file_names(&dest), Vec::<String>::new());
        // A folder in the way of a target.
        fs::create_dir(dest.join("ok.csv")).unwrap();
        assert!(matches!(
            run(&dest, "ok", ExportFormats::ALL),
            Err(ExportToError::TargetIsFolder(p)) if p == dest.join("ok.csv")
        ));
        assert_eq!(file_names(&dest), ["ok.csv"]);
    }

    #[cfg(feature = "fs")]
    #[test]
    fn a_format_that_cannot_be_built_writes_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("dest");
        fs::create_dir(&dest).unwrap();
        // The image is missing: the Overlay fails after the JSON and CSV were built.
        let (f, _) = figure_with_image(&dir.path().join("proj"));
        let err = export_to(
            &f,
            &dir.path().join("no-image-here"),
            &dest,
            "ok",
            ExportFormats::ALL,
            CsvLayout::Long,
        )
        .unwrap_err();
        assert!(matches!(err, ExportToError::Image(_)), "{err}");
        // An uncalibrated Figure.
        let uncal = with_image(Figure::new("u"), "u", None);
        let err = export_to(
            &uncal,
            dir.path(),
            &dest,
            "ok",
            ExportFormats::ALL,
            CsvLayout::Long,
        )
        .unwrap_err();
        assert!(matches!(err, ExportToError::Export(_)), "{err}");
        assert!(file_names(&dest).is_empty());
    }
}
