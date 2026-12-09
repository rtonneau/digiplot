//! Project folder I/O: `<name>.digiplot/` holds a Project and a copy of each Figure's image
//! (ADR 0002, ADR 0008).
//!
//! Format 2, which this build writes:
//!
//! ```text
//! <name>.digiplot/
//!   project.json            format_version 2, name, Shared metadata, Figure slugs in order
//!   figures/<slug>/
//!     figure.json           image file and size, Crop region, Calibration, Datasets, Metadata
//!     image.png | image.jpg the image copy
//!     <export>.json         the Export, and <export>.overlay.png the Overlay
//!   project.v1.json         the format-1 project.json, kept when a save migrated the folder
//! ```
//!
//! Format 1 (one image: everything in `project.json`, the image copy and the Exports beside it)
//! is still read, as a Project of one Figure whose slug comes from the name. Opening it never
//! writes; the next save migrates the folder to format 2 (see [`Project::save`]).
//!
//! The folder functions need the `fs` feature. Without it the same formats are read and written
//! in memory (no file system, as in a browser): [`Project::from_bytes`] and [`Project::to_bytes`]
//! work on the bytes of `project.json` and a map of the other files (keyed by their name in the
//! Project folder, `/`-separated: `figures/<slug>/figure.json`, `figures/<slug>/image.png`), and
//! the folder functions read and write through the same code.

use std::collections::BTreeMap;
#[cfg(feature = "fs")]
use std::ffi::OsStr;
use std::fmt;
#[cfg(feature = "fs")]
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(feature = "fs")]
use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::calibration::Calibration;
use crate::export::slug;
#[cfg(feature = "fs")]
use crate::export::unreserved;
use crate::metadata::Metadata;
use crate::project::{CropRegion, Dataset, Figure, Project, SharedMetadata};

/// Version written to `project.json`. Format 1 is read too (and migrated by the next save).
pub const FORMAT_VERSION: u32 = 2;
/// The format of one image per Project folder, read but no longer written.
const FORMAT_1: u32 = 1;

const PROJECT_FILE: &str = "project.json";
/// Where a migrated folder keeps its format-1 `project.json`.
#[cfg(feature = "fs")]
const PROJECT_V1_FILE: &str = "project.v1.json";
/// The folder of the Figure folders, inside a Project folder.
const FIGURES_DIR: &str = "figures";
/// A Figure's file, inside its Figure folder.
const FIGURE_FILE: &str = "figure.json";
#[cfg(feature = "fs")]
const FOLDER_SUFFIX: &str = "digiplot";
/// How many Projects of one name get their own folder (`-2` ... `-99`) before the next one fails
/// with [`IoError::FolderExists`]: pastes within one second, images of the same name.
#[cfg(feature = "fs")]
const MAX_PASTED_SUFFIX: u32 = 99;
/// How many slugs a new Figure tries (`name`, `name-2`...) before it gives up.
#[cfg(feature = "fs")]
const MAX_FIGURE_SLUGS: usize = 1000;

/// Why reading or writing a Project folder failed.
#[derive(Debug)]
pub enum IoError {
    Io(io::Error),
    /// The image is not a PNG or JPEG file (by extension or content).
    UnsupportedImage(PathBuf),
    /// The image could not be decoded.
    BadImage(PathBuf, String),
    /// The Project folder to create already exists.
    FolderExists(PathBuf),
    /// No `project.json` in the folder.
    MissingProjectFile(PathBuf),
    /// `project.json` is not valid.
    BadProjectFile(String),
    /// `project.json` has a format version this build does not read.
    UnknownVersion(Option<u64>),
    /// The folder's image copy is absent.
    MissingImage(PathBuf),
    /// `image_file` is not one of the fixed names.
    BadImageName(String),
    /// `project.json` or a `figure.json` was changed by someone else since this Project was
    /// opened or last saved (see [`ProjectFile`]); saving now would overwrite their work.
    ChangedOnDisk(PathBuf),
    /// The Project has no Figure: it holds at least one.
    FigureCount(usize),
    /// A Figure's slug cannot name its folder: it is not a slug (lower-case ASCII letters, digits
    /// and single `-`, see [`crate::export::slug`]), or it is empty.
    BadFigureSlug(String),
    /// Two Figures of the Project have the same slug, so they would share a folder.
    DuplicateFigureSlug(String),
    /// A Figure listed in `project.json` has no `figure.json`.
    MissingFigureFile(PathBuf),
    /// A `figure.json` is not valid.
    BadFigureFile(PathBuf, String),
    /// A save would migrate a format-1 folder, but no Figure of the Project is the one its
    /// `project.json` holds (this slug), and a Figure has no image copy in its folder: the
    /// format-2 folder would not open, so nothing was written.
    UnmatchedFormat1Figure(String),
    /// A Figure the Project lists has no image copy in its folder (a Save deleted the folder of
    /// a Figure that was removed, and an undo then brought the Figure back): the folder would no
    /// longer open, so nothing was written.
    FigureWithoutImage(String),
    /// A Project file (zip) is not a readable zip archive.
    BadZip(String),
    /// A Project file holds an entry whose name is absolute, climbs out with `..`, or is not a
    /// usable path (reading refuses the whole file).
    ZipUnsafePath(String),
    /// A Project file holds two entries of the same name.
    ZipDuplicateEntry(String),
    /// A Project file has no `project.json` (at the top, or in its one top-level folder).
    ZipNoProjectFile,
    /// A Project file holds more entries than a Project needs (the limit is given).
    ZipTooManyEntries(usize),
    /// A Project file holds an entry that is larger than the limit (in bytes) once unzipped.
    ZipEntryTooLarge(String, u64),
    /// A Project file is larger than the limit (in bytes) once unzipped (a zip bomb).
    ZipTooLarge(u64),
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "file error: {e}"),
            Self::UnsupportedImage(p) => {
                write!(f, "`{}` is not a PNG or JPEG image", p.display())
            }
            Self::BadImage(p, e) => write!(f, "cannot read image `{}`: {e}", p.display()),
            Self::FolderExists(p) => write!(f, "`{}` already exists", p.display()),
            Self::MissingProjectFile(p) => {
                write!(
                    f,
                    "`{}` has no {PROJECT_FILE}: not a digiplot project",
                    p.display()
                )
            }
            Self::BadProjectFile(e) => write!(f, "invalid {PROJECT_FILE}: {e}"),
            Self::UnknownVersion(Some(v)) => write!(
                f,
                "{PROJECT_FILE} has format version {v}; this digiplot reads versions \
                 {FORMAT_1} and {FORMAT_VERSION}"
            ),
            Self::UnknownVersion(None) => {
                write!(f, "{PROJECT_FILE} has no format version")
            }
            Self::MissingImage(p) => write!(f, "the project image `{}` is missing", p.display()),
            Self::BadImageName(n) => write!(f, "the project names an unsupported image `{n}`"),
            Self::ChangedOnDisk(folder) => write!(
                f,
                "the project files in `{}` ({PROJECT_FILE} or a {FIGURE_FILE}) changed on disk \
                 since they were opened (another digiplot window or program saved them): nothing \
                 was saved. Reopen the project to see those changes, or drive the open window \
                 (Live mode) instead of the folder",
                folder.display()
            ),
            Self::FigureCount(n) => {
                write!(
                    f,
                    "a project holds at least one figure, and this one has {n}"
                )
            }
            Self::BadFigureSlug(s) => write!(
                f,
                "the figure slug `{s}` cannot name a folder: it needs lower-case letters, digits \
                 and `-` only"
            ),
            Self::DuplicateFigureSlug(s) => {
                write!(f, "two figures of the project have the slug `{s}`")
            }
            Self::MissingFigureFile(p) => {
                write!(f, "the figure file `{}` is missing", p.display())
            }
            Self::BadFigureFile(p, e) => write!(f, "invalid figure file `{}`: {e}", p.display()),
            Self::UnmatchedFormat1Figure(s) => write!(
                f,
                "the format-1 {PROJECT_FILE} on disk holds the figure `{s}`, which this project \
                 does not have, so its image has no figure folder to go to: nothing was saved. \
                 Reopen the project to see what is on disk"
            ),
            Self::FigureWithoutImage(s) => write!(
                f,
                "the figure `{s}` has no image copy in its folder (a save deleted the folder of \
                 the removed figure), so nothing was saved. Remove the figure again, or add its \
                 image back as a new figure"
            ),
            Self::BadZip(e) => write!(f, "not a readable Project file (zip): {e}"),
            Self::ZipUnsafePath(n) => write!(
                f,
                "the Project file holds an entry `{n}` with an absolute or `..` path: refused"
            ),
            Self::ZipDuplicateEntry(n) => {
                write!(f, "the Project file holds the entry `{n}` twice: refused")
            }
            Self::ZipNoProjectFile => write!(
                f,
                "the Project file has no {PROJECT_FILE}, at its top or in its one top-level \
                 folder: not a digiplot project"
            ),
            Self::ZipTooManyEntries(max) => {
                write!(f, "the Project file holds more than {max} entries: refused")
            }
            Self::ZipEntryTooLarge(n, max) => write!(
                f,
                "the entry `{n}` of the Project file is larger than {max} bytes unzipped: refused"
            ),
            Self::ZipTooLarge(max) => write!(
                f,
                "the Project file is larger than {max} bytes unzipped: refused"
            ),
        }
    }
}

impl std::error::Error for IoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for IoError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// `project.json` as format 2 writes it. The field order is the file's order.
#[derive(Serialize)]
struct ProjectOut<'a> {
    format_version: u32,
    name: &'a str,
    shared: &'a SharedMetadata,
    figures: Vec<FigureEntryOut<'a>>,
}

/// One Figure in the list of a format-2 `project.json`.
#[derive(Serialize)]
struct FigureEntryOut<'a> {
    slug: &'a str,
}

/// A format-2 `figure.json`: a Figure without its slug (the name of its folder). The field order
/// is the file's order, that of format 1 after the Project name.
#[derive(Serialize)]
struct FigureOut<'a> {
    image_file: &'a str,
    image_width: u32,
    image_height: u32,
    crop: Option<CropRegion>,
    calibration: &'a Calibration,
    datasets: &'a [Dataset],
    metadata: &'a Metadata,
}

/// A format-2 `project.json` as it is read (without its `format_version`).
#[derive(Deserialize)]
struct ProjectIn {
    name: String,
    #[serde(default)]
    shared: SharedMetadata,
    figures: Vec<FigureEntryIn>,
}

#[derive(Deserialize)]
struct FigureEntryIn {
    slug: String,
}

/// `project.json` as format 1 is read (without its `format_version`): only the name is required.
#[derive(Deserialize)]
struct FileIn {
    name: String,
    #[serde(default)]
    image_file: String,
    #[serde(default)]
    image_width: u32,
    #[serde(default)]
    image_height: u32,
    #[serde(default)]
    crop: Option<CropRegion>,
    #[serde(default)]
    calibration: Calibration,
    #[serde(default)]
    datasets: Vec<Dataset>,
    #[serde(default)]
    metadata: Metadata,
}

impl FileIn {
    /// The slug of the Figure this file holds: that of the Project name, else of the image's
    /// stem, so its Export and Overlay keep the names they always had.
    fn slug(&self) -> String {
        Figure::slug_for(&self.name, &self.image_file)
    }

    /// The Project of one Figure this file holds.
    fn into_project(self) -> Project {
        let figure = Figure {
            slug: self.slug(),
            image_file: self.image_file,
            image_width: self.image_width,
            image_height: self.image_height,
            crop: self.crop,
            calibration: self.calibration,
            datasets: self.datasets,
            metadata: self.metadata,
        };
        Project::from_figure(self.name, figure)
    }
}

/// The `format_version` of a parsed `project.json`, if it has a whole-number one.
fn format_of(value: &serde_json::Value) -> Option<u64> {
    value
        .get("format_version")
        .and_then(serde_json::Value::as_u64)
}

/// A parsed `project.json` without its `format_version`, read as `T`.
fn parse_file<T: serde::de::DeserializeOwned>(mut value: serde_json::Value) -> Result<T, IoError> {
    if let Some(obj) = value.as_object_mut() {
        obj.remove("format_version");
    }
    serde_json::from_value(value).map_err(|e| IoError::BadProjectFile(e.to_string()))
}

/// True if `text` is a slug as [`slug`] makes them, and not empty: what may name a Figure folder.
fn is_slug(text: &str) -> bool {
    !text.is_empty() && slug(text) == text
}

/// True if `name` is one of the fixed names of an image copy.
fn is_image_name(name: &str) -> bool {
    matches!(name, "image.png" | "image.jpg")
}

#[cfg(feature = "fs")]
/// Fixed in-folder image name for a source extension (case-insensitive), if supported.
fn image_name_for(path: &Path) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(OsStr::to_str)?
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image.png"),
        "jpg" | "jpeg" => Some("image.jpg"),
        _ => None,
    }
}

#[cfg(feature = "fs")]
/// The fixed in-folder name and the pixel size of an image file to copy into a Project; refused
/// unless it is a PNG or JPEG (by extension and content) that decodes.
fn checked_image(image_path: &Path) -> Result<(&'static str, u32, u32), IoError> {
    let image_file = image_name_for(image_path)
        .ok_or_else(|| IoError::UnsupportedImage(image_path.to_path_buf()))?;
    let (width, height) = image::image_dimensions(image_path)
        .map_err(|e| IoError::BadImage(image_path.to_path_buf(), e.to_string()))?;
    let format = image::ImageReader::open(image_path)?
        .with_guessed_format()?
        .format();
    if !matches!(
        format,
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return Err(IoError::UnsupportedImage(image_path.to_path_buf()));
    }
    Ok((image_file, width, height))
}

#[cfg(feature = "fs")]
/// Write `bytes` to `path` atomically: a temp file beside it (`<name>.tmp`), then a rename over
/// it. The temp file is removed again if the rename fails.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(feature = "fs")]
/// Delete the folders under `figures/` of the Figures `owned` that `listed` (the slugs of the
/// Project just saved) no longer has: a Figure removed, or an add undone, since the last Save.
/// Only folders the saving `ProjectFile` owns are deleted (those of the Figures it opened or
/// created, and of the Figures it added): a folder another writer made is never touched. A folder
/// counts only if it holds a `figure.json` or an image copy. Best effort: the save is done by now.
/// Returns the slugs of the folders that could not be deleted, which stay owned for the next save.
fn remove_orphan_figure_folders(folder: &Path, owned: &[String], listed: &[&str]) -> Vec<String> {
    let mut left = Vec::new();
    for slug in owned {
        if !is_slug(slug) || listed.contains(&slug.as_str()) {
            continue;
        }
        let path = folder.join(FIGURES_DIR).join(slug);
        // `symlink_metadata` does not follow a link: a link to a folder is never deleted through.
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let was_a_figure = path.join(FIGURE_FILE).is_file()
            || path.join("image.png").is_file()
            || path.join("image.jpg").is_file();
        if was_a_figure && fs::remove_dir_all(&path).is_err() {
            left.push(slug.clone());
        }
    }
    left
}

#[cfg(feature = "fs")]
/// Read a file that may be absent (`None`).
fn read_if_there(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(feature = "fs")]
/// Run `create` with `base`, then `base-2`, `base-3`... until one does not fail with
/// [`IoError::FolderExists`] (at most [`MAX_PASTED_SUFFIX`] names; then that error is returned).
/// Any other error stops at once.
pub(crate) fn first_free_name<T>(
    base: &str,
    mut create: impl FnMut(&str) -> Result<T, IoError>,
) -> Result<T, IoError> {
    let mut result = create(base);
    for n in 2..=MAX_PASTED_SUFFIX {
        if !matches!(result, Err(IoError::FolderExists(_))) {
            break;
        }
        result = create(&format!("{base}-{n}"));
    }
    result
}

/// The name of a Project made from an image pasted at `unix_secs` (seconds since 1970-01-01 UTC):
/// `pasted-YYYYMMDD-HHMMSS`, in UTC (the standard library has no local time).
pub fn pasted_name(unix_secs: u64) -> String {
    let days = unix_secs / 86_400;
    let rest = unix_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "pasted-{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The (year, month, day) of the day number `days` since 1970-01-01 (proleptic Gregorian;
/// Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(feature = "fs")]
/// What a path dropped on the window is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// A PNG or JPEG file (by extension): it becomes a Project.
    Image(PathBuf),
    /// A Project folder (`<name>.digiplot`, or any folder holding a `project.json`), also when it
    /// was its `project.json` that was dropped.
    Project(PathBuf),
    /// A Project file (`<name>.digiplot.zip`, see [`crate::project_file`]): it is unzipped to a
    /// new Project folder.
    ProjectFile(PathBuf),
    /// Anything else.
    Unsupported(PathBuf),
}

#[cfg(feature = "fs")]
/// Classify a dropped path (see [`Dropped`]). The path is looked at on disk but nothing is read:
/// an image that is not really a PNG or JPEG, or a folder that is not a Project, is refused when
/// it is opened.
pub fn classify_dropped(path: &Path) -> Dropped {
    if path.is_dir() {
        let is_project_folder = path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|e| e.eq_ignore_ascii_case(FOLDER_SUFFIX));
        return if is_project_folder || path.join(PROJECT_FILE).is_file() {
            Dropped::Project(path.to_path_buf())
        } else {
            Dropped::Unsupported(path.to_path_buf())
        };
    }
    if path.is_file() && crate::project_file::is_project_file_name(path) {
        return Dropped::ProjectFile(path.to_path_buf());
    }
    let is_project_file = path
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|n| n.eq_ignore_ascii_case(PROJECT_FILE));
    if is_project_file && let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        return Dropped::Project(folder.to_path_buf());
    }
    if path.is_file() && image_name_for(path).is_some() {
        return Dropped::Image(path.to_path_buf());
    }
    Dropped::Unsupported(path.to_path_buf())
}

/// The format-2 files of a Project, made in memory before anything is written.
struct Format2Files {
    /// `project.json`.
    project: String,
    /// Per Figure, in order: its slug, its folder and its `figure.json`.
    figures: Vec<(String, PathBuf, String)>,
}

impl Format2Files {
    /// The files of `project` in the Project folder `folder`. Refused, with nothing written, for
    /// a Project without Figures or with a Figure slug that cannot name a folder or is used twice.
    fn of(project: &Project, folder: &Path) -> Result<Self, IoError> {
        if project.figures.is_empty() {
            return Err(IoError::FigureCount(0));
        }
        let mut figures: Vec<(String, PathBuf, String)> = Vec::new();
        for figure in &project.figures {
            if !is_slug(&figure.slug) {
                return Err(IoError::BadFigureSlug(figure.slug.clone()));
            }
            if figures.iter().any(|(s, _, _)| *s == figure.slug) {
                return Err(IoError::DuplicateFigureSlug(figure.slug.clone()));
            }
            let text = pretty(&FigureOut {
                image_file: &figure.image_file,
                image_width: figure.image_width,
                image_height: figure.image_height,
                crop: figure.crop,
                calibration: &figure.calibration,
                datasets: &figure.datasets,
                metadata: &figure.metadata,
            })?;
            figures.push((figure.slug.clone(), figure.folder(folder), text));
        }
        let project = pretty(&ProjectOut {
            format_version: FORMAT_VERSION,
            name: &project.name,
            shared: &project.shared,
            figures: project
                .figures
                .iter()
                .map(|f| FigureEntryOut { slug: &f.slug })
                .collect(),
        })?;
        Ok(Self { project, figures })
    }

    /// The stamp of these files once written.
    #[cfg(feature = "fs")]
    fn stamp(&self) -> ProjectStamp {
        let figures: Vec<(&str, Option<&[u8]>)> = self
            .figures
            .iter()
            .map(|(slug, _, text)| (slug.as_str(), Some(text.as_bytes())))
            .collect();
        ProjectStamp::of_files(self.project.as_bytes(), &figures)
    }
}

/// The text of a Project file: pretty-printed JSON.
fn pretty<T: Serialize>(value: &T) -> Result<String, IoError> {
    serde_json::to_string_pretty(value).map_err(|e| IoError::BadProjectFile(e.to_string()))
}

#[cfg(feature = "fs")]
/// What a save must migrate in a folder whose `project.json` is format 1.
struct Format1OnDisk {
    /// The format-1 `project.json`, kept as `project.v1.json`.
    bytes: Vec<u8>,
    /// The slug of the Figure it holds (as opening it gives).
    slug: String,
    /// Its image copy in the Project folder, if it names one of the fixed names.
    image_file: Option<String>,
}

#[cfg(feature = "fs")]
impl Format1OnDisk {
    /// The format-1 `project.json` in `folder`; `None` when there is none, or it is another
    /// format, or it cannot be read as format 1 (then there is nothing to migrate from).
    fn read(folder: &Path) -> Result<Option<Self>, IoError> {
        let Some(bytes) = read_if_there(&folder.join(PROJECT_FILE))? else {
            return Ok(None);
        };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return Ok(None);
        };
        if format_of(&value) != Some(u64::from(FORMAT_1)) {
            return Ok(None);
        }
        let Ok(file) = parse_file::<FileIn>(value) else {
            return Ok(None);
        };
        Ok(Some(Self {
            slug: file.slug(),
            image_file: Some(file.image_file).filter(|n| is_image_name(n)),
            bytes,
        }))
    }
}

#[cfg(feature = "fs")]
/// The files a format-1 Export or Overlay wrote into the Project folder `folder`, with their
/// names in the Figure folder `target`: `<name>.json` and `<name>.overlay.png` where `<name>` is a
/// slug (as [`crate::export::export_name`] makes them), but never `project.json`. A name a Figure
/// folder reserves (`figure.json`) becomes the one [`crate::export::export_name`] now gives, unless
/// a file of that name is in `folder` or `target` already: that one is newer (written since the
/// names were reserved), so the old file is left where it is.
fn format_1_exports(folder: &Path, target: &Path) -> io::Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name == PROJECT_FILE {
            continue;
        }
        let moved = [".overlay.png", ".json"].iter().find_map(|ext| {
            let stem = name.strip_suffix(ext).filter(|s| is_slug(s))?;
            Some(format!("{}{ext}", unreserved(stem)))
        });
        if let Some(moved) = moved {
            found.push((name, moved));
        }
    }
    let newer = |moved: &str| found.iter().any(|(n, _)| n == moved) || target.join(moved).exists();
    let mut kept: Vec<(String, String)> = found
        .iter()
        .filter(|(name, moved)| name == moved || !newer(moved))
        .cloned()
        .collect();
    kept.sort();
    Ok(kept)
}

/// A Project as read from its folder.
struct Opened {
    project: Project,
    #[cfg_attr(not(feature = "fs"), allow(dead_code))]
    stamp: ProjectStamp,
    /// Format 1: the slug of the Figure whose files are in the Project folder itself.
    #[cfg_attr(not(feature = "fs"), allow(dead_code))]
    format_1_figure: Option<String>,
}

#[cfg(feature = "fs")]
impl Project {
    /// Create `<name>.digiplot/` inside `parent` (name = the image's file stem) with one Figure
    /// named after the image, copy the image into its Figure folder as `image.png` /
    /// `image.jpg`, read its pixel size and write the Project files. Returns the Project and its
    /// folder. Fails if the folder exists or the image is not PNG/JPEG.
    pub fn create(image_path: &Path, parent: &Path) -> Result<(Project, PathBuf), IoError> {
        Self::create_from_file(image_path, parent, false)
    }

    /// [`Project::create`], but when `<stem>.digiplot` is taken the Project is `<stem>-2`,
    /// `<stem>-3`... (as for a paste), so an image dropped twice, or two images of the same name,
    /// each get a Project.
    pub fn create_available(
        image_path: &Path,
        parent: &Path,
    ) -> Result<(Project, PathBuf), IoError> {
        Self::create_from_file(image_path, parent, true)
    }

    fn create_from_file(
        image_path: &Path,
        parent: &Path,
        numbered: bool,
    ) -> Result<(Project, PathBuf), IoError> {
        let (image_file, width, height) = checked_image(image_path)?;
        let name = image_path
            .file_stem()
            .and_then(OsStr::to_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("project");
        let create = |name: &str| {
            Self::create_folder(name, parent, image_file, (width, height), |target| {
                fs::copy(image_path, target)
                    .map(|_| ())
                    .map_err(IoError::from)
            })
        };
        if numbered {
            first_free_name(name, create)
        } else {
            create(name)
        }
    }

    /// Create `<name>.digiplot/` inside `parent` from an image in memory (a pasted one): it is
    /// written as `image.png`, and the Project is named `name`. Fails if the folder exists.
    pub fn create_from_image(
        image: &RgbaImage,
        name: &str,
        parent: &Path,
    ) -> Result<(Project, PathBuf), IoError> {
        Self::create_folder(name, parent, "image.png", image.dimensions(), |target| {
            image
                .save_with_format(target, image::ImageFormat::Png)
                .map_err(|e| IoError::BadImage(target.to_path_buf(), e.to_string()))
        })
    }

    /// [`Project::create_from_image`] for an image just pasted: the Project is named
    /// `pasted-<timestamp>` (see [`pasted_name`]; `unix_secs` is the time of the paste), with a
    /// `-2`, `-3`... suffix if that folder is already there (two pastes within one second).
    pub fn create_pasted(
        image: &RgbaImage,
        parent: &Path,
        unix_secs: u64,
    ) -> Result<(Project, PathBuf), IoError> {
        first_free_name(&pasted_name(unix_secs), |name| {
            Self::create_from_image(image, name, parent)
        })
    }

    /// The folder, the Figure folder with the copy of the image (written by `write_image` to the
    /// path it is given) and the Project files of a new Project; the folder is removed again if
    /// anything fails.
    fn create_folder(
        name: &str,
        parent: &Path,
        image_file: &str,
        (width, height): (u32, u32),
        write_image: impl FnOnce(&Path) -> Result<(), IoError>,
    ) -> Result<(Project, PathBuf), IoError> {
        let folder = parent.join(format!("{name}.{FOLDER_SUFFIX}"));
        fs::create_dir_all(parent)?;
        // One step, so a folder that is there already (or made meanwhile) is never taken over,
        // nor removed again if a later step fails.
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                return Err(IoError::FolderExists(folder));
            }
            Err(e) => return Err(e.into()),
        }

        let mut figure = Figure::new(Figure::slug_for(name, image_file));
        figure.image_file = image_file.to_string();
        figure.image_width = width;
        figure.image_height = height;
        let figure_folder = figure.folder(&folder);
        let project = Project::from_figure(name, figure);

        let result = fs::create_dir_all(&figure_folder)
            .map_err(IoError::from)
            .and_then(|()| write_image(&figure_folder.join(image_file)))
            .and_then(|()| project.save(&folder));
        if let Err(e) = result {
            let _ = fs::remove_dir_all(&folder);
            return Err(e);
        }
        Ok((project, folder))
    }

    /// Write the Project into its folder as format 2: each Figure's `figures/<slug>/figure.json`,
    /// then `project.json`, each file atomically (temp file, then rename). This does not look at
    /// what is on disk: [`ProjectFile::save_checked`] does. Refused, with nothing written, for a
    /// Project without Figures or with a Figure slug that cannot name a folder or is used twice.
    ///
    /// A format-1 folder is migrated by this save, in an order that leaves a folder that opens
    /// after any step (as format 1 until `project.json` is replaced, as format 2 after):
    /// 1. each Figure's `figure.json` is written;
    /// 2. the image copy is copied into the folder of the Figure the format-1 file held (the one
    ///    of the same slug), and its Exports (`<name>.json`, `<name>.overlay.png`) are moved there;
    /// 3. the format-1 `project.json` is copied to `project.v1.json`;
    /// 4. `project.json` is replaced by the format-2 one;
    /// 5. the image copy left in the Project folder is removed. The save is done by then, so a
    ///    failure here is not an error: the leftover is never read.
    ///
    /// A Figure the Project lists must have its image copy in its folder (or, in a format-1 folder,
    /// be the one that takes the image copy of the Project folder), else the save is refused with
    /// [`IoError::FigureWithoutImage`] and nothing is written: the folder would no longer open.
    ///
    /// Last, [`ProjectFile`] deletes the folders of Figures it owns that the Project no longer lists
    /// (a Figure removed, or an add undone, since the last save; see
    /// `remove_orphan_figure_folders`). A Figure is removed in the model at once but loses its
    /// folder only here, so an undo before the save restores it whole. After a save,
    /// `History::prune` with `ProjectFile::has_images` drops the undo and redo steps that would
    /// bring back a Figure whose folder is gone. This unchecked save owns no folder, so it deletes
    /// none.
    ///
    /// When no Figure has the slug of the format-1 file, its files stay where they are; if a Figure
    /// then has no image copy in its folder, the folder would no longer open, so the save is
    /// refused with [`IoError::UnmatchedFormat1Figure`] and nothing is written.
    pub fn save(&self, folder: &Path) -> Result<(), IoError> {
        self.save_stamped(folder, None, &[], &mut || Ok(()))
            .map(|_| ())
    }

    /// [`Project::save`], returning the stamp of the files written. `format_1_figure` is the slug
    /// of the Figure whose files a format-1 folder holds, as the caller opened it (see
    /// [`ProjectFile`]); it is tried before the slug the `project.json` on disk gives, which
    /// another writer may have changed since. `checkpoint` runs before each step that writes,
    /// moves or removes a file, and an error from it fails the save there (a test stops a
    /// migration half way with it). `owned` are the slugs of the Figure folders the caller made or
    /// opened: only those can be deleted as orphans. Returns the stamp and the slugs now owned.
    fn save_stamped(
        &self,
        folder: &Path,
        format_1_figure: Option<&str>,
        owned: &[String],
        checkpoint: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<(ProjectStamp, Vec<String>), IoError> {
        let files = Format2Files::of(self, folder)?;
        let format_1 = Format1OnDisk::read(folder)?;
        // Where the image copy and Exports of a format-1 folder go: decided before any write.
        let target = match &format_1 {
            Some(v1) => self.format_1_target(&files, folder, v1, format_1_figure)?,
            None => None,
        };
        // Every listed Figure must open after the save: its image copy is in its folder, or comes
        // there from the Project folder.
        for (figure, (_, figure_folder, _)) in self.figures.iter().zip(&files.figures) {
            let coming = target == Some(figure_folder.as_path())
                && is_image_name(&figure.image_file)
                && folder.join(&figure.image_file).is_file();
            if !coming && !figure.image_path(figure_folder).is_file() {
                return Err(IoError::FigureWithoutImage(figure.slug.clone()));
            }
        }

        for (_, figure_folder, text) in &files.figures {
            fs::create_dir_all(figure_folder)?;
            checkpoint()?;
            write_atomic(&figure_folder.join(FIGURE_FILE), text.as_bytes())?;
        }

        // The image copy the Project folder still holds, once it is copied into its Figure folder.
        let mut copied_image = None;
        if let Some(v1) = &format_1 {
            if let Some(target) = target {
                if let Some(image_file) = &v1.image_file {
                    let image = folder.join(image_file);
                    if image.is_file() {
                        checkpoint()?;
                        fs::copy(&image, target.join(image_file))?;
                        copied_image = Some(image);
                    }
                }
                for (name, moved) in format_1_exports(folder, target)? {
                    checkpoint()?;
                    fs::rename(folder.join(&name), target.join(&moved))?;
                }
            }
            checkpoint()?;
            write_atomic(&folder.join(PROJECT_V1_FILE), &v1.bytes)?;
        }

        checkpoint()?;
        write_atomic(&folder.join(PROJECT_FILE), files.project.as_bytes())?;

        if let Some(image) = copied_image {
            // Not an error: the folder is format 2 now and never reads this file.
            let _ = checkpoint().and_then(|()| fs::remove_file(image));
        }
        // Not an error either: the Figures the Project no longer has lose their folders only now.
        let listed: Vec<&str> = files.figures.iter().map(|(s, _, _)| s.as_str()).collect();
        let left = remove_orphan_figure_folders(folder, owned, &listed);
        let now_owned = listed.iter().map(|s| s.to_string()).chain(left).collect();
        Ok((files.stamp(), now_owned))
    }

    /// The Figure folder that takes the image copy and Exports of the format-1 file `v1` in
    /// `folder`: that of the Figure `format_1_figure`, else of the Figure of `v1`'s slug. `None`
    /// when no Figure has either slug and every Figure has its image copy in its folder already
    /// (the format-1 files then stay where they are); refused with
    /// [`IoError::UnmatchedFormat1Figure`] when a Figure has none, since the format-2 folder
    /// would not open.
    fn format_1_target<'f>(
        &self,
        files: &'f Format2Files,
        folder: &Path,
        v1: &Format1OnDisk,
        format_1_figure: Option<&str>,
    ) -> Result<Option<&'f Path>, IoError> {
        let target = [format_1_figure, Some(v1.slug.as_str())]
            .into_iter()
            .flatten()
            .find_map(|slug| files.figures.iter().find(|(s, _, _)| s == slug))
            .map(|(_, figure_folder, _)| figure_folder.as_path());
        if target.is_none()
            && self
                .figures
                .iter()
                .any(|f| !f.image_path(&f.folder(folder)).is_file())
        {
            return Err(IoError::UnmatchedFormat1Figure(v1.slug.clone()));
        }
        Ok(target)
    }

    /// Read a Project folder (format 2, or format 1 as a Project of one Figure); a Dataset
    /// without a colour gets its palette colour. Nothing is written. Fails on a missing or
    /// unknown-version `project.json`, a missing or invalid `figure.json`, or a missing image
    /// copy.
    pub fn open(folder: &Path) -> Result<Project, IoError> {
        Self::open_stamped(folder).map(|opened| opened.project)
    }

    /// [`Project::open`], also returning the stamp of the bytes that were read and where the
    /// Figure files are.
    fn open_stamped(folder: &Path) -> Result<Opened, IoError> {
        let Some(bytes) = read_if_there(&folder.join(PROJECT_FILE))? else {
            return Err(IoError::MissingProjectFile(folder.to_path_buf()));
        };
        Self::open_source(&bytes, &FolderSource(folder))
    }
}

/// The files of a Project, read by name: the Project folder, or a map in memory. Names are
/// relative to the Project folder and `/`-separated (`figures/<slug>/figure.json`).
trait ProjectSource {
    /// The bytes of the file, `None` when there is no such file.
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>>;
    /// True if there is such a file.
    fn has(&self, name: &str) -> bool;
    /// The file as an error message names it.
    fn path(&self, name: &str) -> PathBuf;
}

/// The files in a Project folder.
#[cfg(feature = "fs")]
struct FolderSource<'a>(&'a Path);

#[cfg(feature = "fs")]
impl ProjectSource for FolderSource<'_> {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        read_if_there(&self.path(name))
    }

    fn has(&self, name: &str) -> bool {
        self.path(name).is_file()
    }

    fn path(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.0.to_path_buf(), |path, part| path.join(part))
    }
}

/// The files of a Project held in memory (the map of [`Project::from_bytes`]).
struct MapSource<'a>(&'a BTreeMap<String, Vec<u8>>);

impl ProjectSource for MapSource<'_> {
    fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(name).cloned())
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn path(&self, name: &str) -> PathBuf {
        PathBuf::from(name)
    }
}

/// The files of a Project in memory: `project.json` and the others by name (the Figure files,
/// and the image copies when the Project was made from images). See [`Project::to_bytes`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectBytes {
    /// The bytes of `project.json`.
    pub project_json: Vec<u8>,
    /// The other files, by name in the Project folder: `figures/<slug>/figure.json`, and
    /// `figures/<slug>/image.png` or `image.jpg` (and, for a format-1 Project, `image.png` or
    /// `image.jpg` at the top).
    pub files: BTreeMap<String, Vec<u8>>,
}

impl ProjectBytes {
    /// The Project these files hold (see [`Project::from_bytes`]).
    pub fn open(&self) -> Result<Project, IoError> {
        Project::from_bytes(&self.project_json, &self.files)
    }
}

impl Project {
    /// Read a Project (format 2, or format 1 as a Project of one Figure) from the bytes of its
    /// `project.json` and the other files by name (see [`ProjectBytes`]): the Project folder's
    /// files without a file system. A Dataset without a colour gets its palette colour. Fails
    /// like [`Project::open`]: an invalid or unknown-version `project.json`, a missing or
    /// invalid `figure.json`, a missing image copy.
    pub fn from_bytes(
        project_json: &[u8],
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Project, IoError> {
        Self::open_source(project_json, &MapSource(files)).map(|opened| opened.project)
    }

    /// The Project as format 2 files in memory: `project.json` and each Figure's
    /// `figures/<slug>/figure.json`, byte for byte what [`Project::save`] writes. Image copies are
    /// not in the Project: add them to `files` under [`Figure::image_key`]. Refused, as a save
    /// is, for a Project without Figures or with a Figure slug that cannot name a folder or is
    /// used twice.
    pub fn to_bytes(&self) -> Result<ProjectBytes, IoError> {
        let files = Format2Files::of(self, Path::new(""))?;
        Ok(ProjectBytes {
            project_json: files.project.into_bytes(),
            files: files
                .figures
                .into_iter()
                .zip(&self.figures)
                .map(|((_, _, text), figure)| (figure.file_key(FIGURE_FILE), text.into_bytes()))
                .collect(),
        })
    }

    /// A new Project of one Figure named `name`, made from the bytes of a PNG or JPEG image: the
    /// image is kept as it is (`image.png` or `image.jpg`, by its content). The files are returned
    /// with it, `figure.json` and the image copy included. Fails if the image is not a PNG or
    /// JPEG that decodes.
    pub fn from_image_bytes(name: &str, image: &[u8]) -> Result<(Project, ProjectBytes), IoError> {
        let (image_file, width, height) = checked_image_bytes(image, Path::new(name))?;
        let mut figure = Figure::new(Figure::slug_for(name, image_file));
        figure.image_file = image_file.to_string();
        figure.image_width = width;
        figure.image_height = height;
        let image_key = figure.image_key();
        let project = Project::from_figure(name, figure);
        let mut bytes = project.to_bytes()?;
        bytes.files.insert(image_key, image.to_vec());
        Ok((project, bytes))
    }

    /// [`Project::from_image_bytes`] for an image just pasted: the Project is named
    /// `pasted-<timestamp>` (see [`pasted_name`]; `unix_secs` is the time of the paste, given by
    /// the caller: the library has no clock).
    pub fn pasted_from_image_bytes(
        image: &[u8],
        unix_secs: u64,
    ) -> Result<(Project, ProjectBytes), IoError> {
        Self::from_image_bytes(&pasted_name(unix_secs), image)
    }

    /// Read a Project from `source`, given the bytes of its `project.json`.
    fn open_source(bytes: &[u8], source: &dyn ProjectSource) -> Result<Opened, IoError> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        let mut opened = match format_of(&value) {
            Some(v) if v == u64::from(FORMAT_VERSION) => Self::open_format_2(source, bytes, value)?,
            Some(v) if v == u64::from(FORMAT_1) => Self::open_format_1(source, bytes, value)?,
            other => return Err(IoError::UnknownVersion(other)),
        };
        for figure in &mut opened.project.figures {
            figure.fill_missing_colours();
        }
        Ok(opened)
    }

    fn open_format_1(
        source: &dyn ProjectSource,
        bytes: &[u8],
        value: serde_json::Value,
    ) -> Result<Opened, IoError> {
        let file: FileIn = parse_file(value)?;
        if !is_image_name(&file.image_file) {
            return Err(IoError::BadImageName(file.image_file));
        }
        if !source.has(&file.image_file) {
            return Err(IoError::MissingImage(source.path(&file.image_file)));
        }
        let slug = file.slug();
        Ok(Opened {
            project: file.into_project(),
            stamp: ProjectStamp::of_files(bytes, &[]),
            format_1_figure: Some(slug),
        })
    }

    fn open_format_2(
        source: &dyn ProjectSource,
        bytes: &[u8],
        value: serde_json::Value,
    ) -> Result<Opened, IoError> {
        let file: ProjectIn = parse_file(value)?;
        if file.figures.is_empty() {
            return Err(IoError::FigureCount(0));
        }
        let mut figures: Vec<Figure> = Vec::with_capacity(file.figures.len());
        let mut figure_bytes: Vec<Vec<u8>> = Vec::with_capacity(file.figures.len());
        for entry in file.figures {
            if !is_slug(&entry.slug) {
                return Err(IoError::BadFigureSlug(entry.slug));
            }
            if figures.iter().any(|f| f.slug == entry.slug) {
                return Err(IoError::DuplicateFigureSlug(entry.slug));
            }
            let name = figure_file_key(&entry.slug);
            let Some(text) = source.read(&name)? else {
                return Err(IoError::MissingFigureFile(source.path(&name)));
            };
            let read: Figure = serde_json::from_slice(&text)
                .map_err(|e| IoError::BadFigureFile(source.path(&name), e.to_string()))?;
            // The slug is the folder's name, whatever the file says.
            let figure = Figure {
                slug: entry.slug,
                ..read
            };
            if !is_image_name(&figure.image_file) {
                return Err(IoError::BadImageName(figure.image_file));
            }
            let image = figure.image_key();
            if !source.has(&image) {
                return Err(IoError::MissingImage(source.path(&image)));
            }
            figures.push(figure);
            figure_bytes.push(text);
        }
        let stamped: Vec<(&str, Option<&[u8]>)> = figures
            .iter()
            .zip(&figure_bytes)
            .map(|(f, b)| (f.slug.as_str(), Some(b.as_slice())))
            .collect();
        let stamp = ProjectStamp::of_files(bytes, &stamped);
        Ok(Opened {
            project: Project {
                name: file.name,
                shared: file.shared,
                figures,
            },
            stamp,
            format_1_figure: None,
        })
    }
}

/// The name of the `figure.json` of the Figure `slug` (a checked one) in the Project folder.
fn figure_file_key(slug: &str) -> String {
    format!("{FIGURES_DIR}/{slug}/{FIGURE_FILE}")
}

/// The fixed name of an image copy and its pixel size, from the bytes of a PNG or JPEG image
/// (by its content); refused when it is another format or does not decode. `label` names the
/// image in the error.
pub fn checked_image_bytes(
    image: &[u8],
    label: &Path,
) -> Result<(&'static str, u32, u32), IoError> {
    let reader = image::ImageReader::new(io::Cursor::new(image)).with_guessed_format()?;
    let image_file = match reader.format() {
        Some(image::ImageFormat::Png) => "image.png",
        Some(image::ImageFormat::Jpeg) => "image.jpg",
        _ => return Err(IoError::UnsupportedImage(label.to_path_buf())),
    };
    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| IoError::BadImage(label.to_path_buf(), e.to_string()))?;
    Ok((image_file, width, height))
}

/// Decode the bytes of a PNG or JPEG image. `label` names the image in the error.
pub fn decode_image_bytes(image: &[u8], label: &Path) -> Result<image::DynamicImage, IoError> {
    image::load_from_memory(image)
        .map_err(|e| IoError::BadImage(label.to_path_buf(), e.to_string()))
}

impl Figure {
    /// This Figure's folder in format 2: `figures/<slug>/` inside the Project folder, holding its
    /// `figure.json`, image copy and Exports. The slug is made a slug again (as for
    /// [`crate::export::export_name`]), so a Figure never names a folder outside `figures/`.
    /// While a folder is still format 1 the Figure's files are in the Project folder itself:
    /// [`ProjectFile::figure_folder`] knows which.
    pub fn folder(&self, project_folder: &Path) -> PathBuf {
        project_folder.join(FIGURES_DIR).join(slug(&self.slug))
    }

    /// Path of the image copy inside the Figure's folder (see [`ProjectFile::figure_folder`]).
    pub fn image_path(&self, figure_folder: &Path) -> PathBuf {
        figure_folder.join(&self.image_file)
    }

    /// The name of one of this Figure's files in the Project folder, `/`-separated:
    /// `figures/<slug>/<name>` (the key of the map of [`Project::from_bytes`]).
    pub fn file_key(&self, name: &str) -> String {
        format!("{FIGURES_DIR}/{}/{name}", slug(&self.slug))
    }

    /// The name of the image copy in the Project folder (see [`Figure::file_key`]).
    pub fn image_key(&self) -> String {
        self.file_key(&self.image_file)
    }

    /// Decode the image copy from its bytes (the file named by [`Figure::image_key`]).
    pub fn decode_image(&self, image: &[u8]) -> Result<image::DynamicImage, IoError> {
        decode_image_bytes(image, Path::new(&self.image_key()))
    }

    /// The Figure for an image to add to `project`, from the bytes of a PNG or JPEG image: its
    /// slug is that of `name`, made unique (`fig`, `fig-2`...). Pass it to
    /// [`crate::ops::add_figure`] and keep the image bytes under [`Figure::image_key`] with the
    /// Project's other files. Fails if the image is not a PNG or JPEG that decodes.
    pub fn from_image_bytes(
        project: &Project,
        name: &str,
        image: &[u8],
    ) -> Result<Figure, IoError> {
        let (image_file, width, height) = checked_image_bytes(image, Path::new(name))?;
        Ok(Figure {
            slug: project.unused_slug(name),
            image_file: image_file.to_string(),
            image_width: width,
            image_height: height,
            ..Figure::default()
        })
    }

    /// Decode the image copy in the Figure's folder (see [`ProjectFile::figure_folder`]).
    #[cfg(feature = "fs")]
    pub fn load_image(&self, figure_folder: &Path) -> Result<image::DynamicImage, IoError> {
        let path = self.image_path(figure_folder);
        let bytes = fs::read(&path).map_err(|e| IoError::BadImage(path.clone(), e.to_string()))?;
        decode_image_bytes(&bytes, &path)
    }
}

/// What the Project files held when a Project was opened or last saved: `project.json` and, for
/// format 2, the `figure.json` of each Figure it lists (their total length and a hash of their
/// bytes). Only compared within one process, so the hash need not be stable across builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectStamp {
    len: u64,
    hash: u64,
}

impl ProjectStamp {
    /// The stamp of `project.json` and of the Figure files it lists, in its order: each by slug,
    /// `None` when absent.
    fn of_files(project: &[u8], figures: &[(&str, Option<&[u8]>)]) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        project.hash(&mut hasher);
        let mut len = project.len() as u64;
        for (slug, bytes) in figures {
            slug.hash(&mut hasher);
            bytes.hash(&mut hasher);
            len += bytes.map_or(0, |b| b.len() as u64);
        }
        Self {
            len,
            hash: hasher.finish(),
        }
    }

    #[cfg(feature = "fs")]
    /// The stamp of the Project files as they are on disk now: `project.json` and, when it is
    /// format 2, the `figure.json` of each Figure it lists. `None` if `project.json` is not there.
    pub fn read(folder: &Path) -> Result<Option<Self>, IoError> {
        let Some(project) = read_if_there(&folder.join(PROJECT_FILE))? else {
            return Ok(None);
        };
        let mut figures: Vec<(String, Option<Vec<u8>>)> = Vec::new();
        for slug in listed_slugs(&project) {
            // A slug that cannot name a folder is never read (nor opened): it only counts as text
            // of `project.json`.
            if is_slug(&slug) {
                let bytes = read_if_there(&figure_file(folder, &slug))?;
                figures.push((slug, bytes));
            }
        }
        let figures: Vec<(&str, Option<&[u8]>)> = figures
            .iter()
            .map(|(slug, bytes)| (slug.as_str(), bytes.as_deref()))
            .collect();
        Ok(Some(Self::of_files(&project, &figures)))
    }
}

#[cfg(feature = "fs")]
/// The `figure.json` of the Figure `slug` (a checked one) in the Project folder `folder`.
fn figure_file(folder: &Path, slug: &str) -> PathBuf {
    folder.join(FIGURES_DIR).join(slug).join(FIGURE_FILE)
}

#[cfg(feature = "fs")]
/// The Figure slugs a format-2 `project.json` lists, in order; none for another format or a file
/// that is not JSON.
fn listed_slugs(project_json: &[u8]) -> Vec<String> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(project_json) else {
        return Vec::new();
    };
    if format_of(&value) != Some(u64::from(FORMAT_VERSION)) {
        return Vec::new();
    }
    value
        .get("figures")
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|f| f.get("slug")?.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(feature = "fs")]
/// A Project folder with the stamp of its files as this process last read or wrote them: the
/// two-writer guard (ADR 0005). A checked save refuses with [`IoError::ChangedOnDisk`] when
/// another writer (a second digiplot, an agent working on the folder) changed `project.json` or
/// a `figure.json` since, so nobody's work is silently overwritten. [`Project::save`] stays the
/// unchecked write.
///
/// It also knows where each Figure's files are ([`ProjectFile::figure_folder`]): in the Project
/// folder itself while it is still format 1, in `figures/<slug>/` once a save wrote format 2.
#[derive(Debug, Clone)]
pub struct ProjectFile {
    folder: PathBuf,
    stamp: ProjectStamp,
    /// Format 1 on disk: the slug of the Figure whose files are in the Project folder itself.
    format_1_figure: Option<String>,
    /// The slugs of the Figure folders this ProjectFile owns: those of the Figures listed when it
    /// opened or last saved the folder, and of the Figures it made with `new_figure_from_*`. Only
    /// these are deleted by a save once the Project no longer lists them; a folder another writer
    /// made is never touched.
    owned: Vec<String>,
}

#[cfg(feature = "fs")]
impl ProjectFile {
    /// Open a Project folder like [`Project::open`] and record the stamp of what was read.
    pub fn open(folder: &Path) -> Result<(Self, Project), IoError> {
        let opened = Project::open_stamped(folder)?;
        let file = Self {
            folder: folder.to_path_buf(),
            stamp: opened.stamp,
            format_1_figure: opened.format_1_figure,
            owned: opened
                .project
                .figures
                .iter()
                .map(|f| f.slug.clone())
                .collect(),
        };
        Ok((file, opened.project))
    }

    /// Create a Project folder like [`Project::create`] and record the stamp of what was written.
    pub fn create(image_path: &Path, parent: &Path) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create(image_path, parent)?;
        Ok((Self::written(folder)?, project))
    }

    /// Create a Project folder like [`Project::create_available`] and record the stamp of what was
    /// written.
    pub fn create_available(image_path: &Path, parent: &Path) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create_available(image_path, parent)?;
        Ok((Self::written(folder)?, project))
    }

    /// Create a Project folder like [`Project::create_pasted`] and record the stamp of what was
    /// written.
    pub fn create_pasted(
        image: &RgbaImage,
        parent: &Path,
        unix_secs: u64,
    ) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create_pasted(image, parent, unix_secs)?;
        Ok((Self::written(folder)?, project))
    }

    /// A folder this process just wrote as format 2, with the stamp of its files.
    fn written(folder: PathBuf) -> Result<Self, IoError> {
        let stamp = ProjectStamp::read(&folder)?
            .ok_or_else(|| IoError::MissingProjectFile(folder.clone()))?;
        let owned = listed_slugs(&fs::read(folder.join(PROJECT_FILE))?);
        Ok(Self {
            folder,
            stamp,
            format_1_figure: None,
            owned,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Own the Figure folders under `figures/` that the Project does not list and that hold a
    /// Figure (a `figure.json` or an image copy), so the next [`ProjectFile::save_checked`]
    /// deletes them. For a Draft only (ADR 0009): an autosave keeps the folder of a removed Figure,
    /// and after a restart this window is the only writer, so that folder is its to delete. Not
    /// for a Project another program may be writing to: there such a folder may be a Figure that
    /// writer just added and has not listed yet, and [`ProjectFile::open`] never owns it.
    pub fn own_unlisted_figure_folders(&mut self) {
        let found = unlisted_figure_folders(&self.folder, &self.owned);
        self.owned.extend(found);
    }

    /// The stamp recorded at the last open or save.
    pub fn stamp(&self) -> ProjectStamp {
        self.stamp
    }

    /// The format of the folder as last read or written: 1 until a save migrates it, then
    /// [`FORMAT_VERSION`].
    pub fn format(&self) -> u32 {
        if self.format_1_figure.is_some() {
            FORMAT_1
        } else {
            FORMAT_VERSION
        }
    }

    /// The folder holding `figure`'s image copy and Exports: its `figures/<slug>/` (see
    /// [`Figure::folder`]), or the Project folder itself for the Figure of a folder still in
    /// format 1 (until a save migrates it).
    pub fn figure_folder(&self, figure: &Figure) -> PathBuf {
        if self.format_1_figure.as_deref() == Some(figure.slug.as_str()) {
            self.folder.clone()
        } else {
            figure.folder(&self.folder)
        }
    }

    /// The Figure for an image file about to be added to `project`: the image is copied into a
    /// new `figures/<slug>/` folder as `image.png` / `image.jpg` (the slug is that of the file's
    /// stem, made unique: `fig`, `fig-2`...). Pass the Figure to [`crate::ops::add_figure`]; the
    /// model change is undoable and the copy stays on disk until a Save decides (see
    /// [`ProjectFile::save_checked`]). Fails if the image is not a PNG or JPEG that decodes.
    pub fn new_figure_from_file(
        &mut self,
        project: &Project,
        image_path: &Path,
    ) -> Result<Figure, IoError> {
        let (image_file, width, height) = checked_image(image_path)?;
        let stem = image_path
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        self.new_figure(project, stem, image_file, (width, height), |target| {
            fs::copy(image_path, target)
                .map(|_| ())
                .map_err(IoError::from)
        })
    }

    /// [`ProjectFile::new_figure_from_file`] for an image in memory (a pasted one): written as
    /// `image.png`, in a Figure folder whose slug comes from `name`.
    pub fn new_figure_from_image(
        &mut self,
        project: &Project,
        image: &RgbaImage,
        name: &str,
    ) -> Result<Figure, IoError> {
        self.new_figure(project, name, "image.png", image.dimensions(), |target| {
            image
                .save_with_format(target, image::ImageFormat::Png)
                .map_err(|e| IoError::BadImage(target.to_path_buf(), e.to_string()))
        })
    }

    /// Make the folder of a new Figure and write its image there (by `write_image`, given the
    /// path). The slug is the first free one from `stem` that no Figure of `project` has and
    /// whose folder does not exist yet, so the image of a Figure removed (or an add undone) but
    /// not yet cleaned by a Save is never overwritten. The folder is removed again if the image
    /// cannot be written.
    fn new_figure(
        &mut self,
        project: &Project,
        stem: &str,
        image_file: &str,
        (width, height): (u32, u32),
        write_image: impl FnOnce(&Path) -> Result<(), IoError>,
    ) -> Result<Figure, IoError> {
        fs::create_dir_all(self.folder.join(FIGURES_DIR))?;
        // Never the slug of the Figure a format-1 folder still holds in the Project folder, even
        // when the Project no longer lists it: a Save would move that old image over this one.
        let format_1_figure = self.format_1_figure.clone();
        let candidates = project
            .unused_slugs(stem)
            .filter(|c| format_1_figure.as_deref() != Some(c.as_str()));
        for candidate in candidates.take(MAX_FIGURE_SLUGS) {
            let figure = Figure {
                slug: candidate,
                image_file: image_file.to_string(),
                image_width: width,
                image_height: height,
                ..Figure::default()
            };
            let folder = figure.folder(&self.folder);
            match fs::create_dir(&folder) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
            if let Err(e) = write_image(&figure.image_path(&folder)) {
                let _ = fs::remove_dir_all(&folder);
                return Err(e);
            }
            self.owned.push(figure.slug.clone());
            return Ok(figure);
        }
        Err(IoError::FolderExists(self.folder.join(FIGURES_DIR)))
    }

    /// True if every Figure of `project` still has its image copy in its folder. After a Save
    /// deleted the folders of removed Figures, [`crate::History::prune`] with this forgets the
    /// undo and redo steps that would bring back a Figure without its image.
    pub fn has_images(&self, project: &Project) -> bool {
        project
            .figures
            .iter()
            .all(|f| f.image_path(&self.figure_folder(f)).is_file())
    }

    /// True if the Project files on disk are exactly what saving `project` writes (format 2): after
    /// a save that failed half way, whether the folder holds a given version of the Project.
    pub fn holds(&self, project: &Project) -> Result<bool, IoError> {
        let files = Format2Files::of(project, &self.folder)?;
        Ok(ProjectStamp::read(&self.folder)? == Some(files.stamp()))
    }

    /// True if the Project files are not what this process last read or wrote (`project.json`
    /// or a `figure.json` changed, or `project.json` is gone).
    pub fn changed_on_disk(&self) -> Result<bool, IoError> {
        Ok(ProjectStamp::read(&self.folder)? != Some(self.stamp))
    }

    /// Save unless the files changed on disk since the last open or save, in which case nothing
    /// is written and the error is [`IoError::ChangedOnDisk`]. On success the stamp follows the
    /// write, and a format-1 folder is format 2 (see [`Project::save`]). (The check and the
    /// write are not one atomic step: two writers racing within the same instant can still
    /// collide; the guard catches the ordinary overlap.)
    pub fn save_checked(&mut self, project: &Project) -> Result<(), IoError> {
        self.save_checked_with(project, &mut || Ok(()))
    }

    /// [`ProjectFile::save_checked`] with a `checkpoint` (see [`Project::save_stamped`]).
    fn save_checked_with(
        &mut self,
        project: &Project,
        checkpoint: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<(), IoError> {
        if self.changed_on_disk()? {
            return Err(IoError::ChangedOnDisk(self.folder.clone()));
        }
        self.save_overwriting_with(project, checkpoint)
    }

    /// Save whatever is on disk (the user agreed to overwrite) and take the new stamp.
    pub fn save_overwriting(&mut self, project: &Project) -> Result<(), IoError> {
        self.save_overwriting_with(project, &mut || Ok(()))
    }

    /// [`ProjectFile::save_overwriting`] with a `checkpoint` (see [`Project::save_stamped`]).
    ///
    /// A save that fails half way may have written some of the files already (a `figure.json`).
    /// That change is this save's, not another writer's: the stamp follows it, so saving again
    /// is not refused as a change on disk. A save that changed nothing keeps the stamp.
    fn save_overwriting_with(
        &mut self,
        project: &Project,
        checkpoint: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<(), IoError> {
        self.write(project, true, checkpoint)
    }

    /// Write the Project files and take the new stamp. `delete_orphans` is whether the folders of
    /// Figures the Project no longer lists are deleted (a Save) or stay, owned, for a later save
    /// to delete (an autosave, which must not make the removal of a Figure impossible to undo).
    fn write(
        &mut self,
        project: &Project,
        delete_orphans: bool,
        checkpoint: &mut dyn FnMut() -> io::Result<()>,
    ) -> Result<(), IoError> {
        let before = ProjectStamp::read(&self.folder)?;
        let format_1_figure = self.format_1_figure.as_deref();
        let owned: &[String] = if delete_orphans { &self.owned } else { &[] };
        match project.save_stamped(&self.folder, format_1_figure, owned, checkpoint) {
            Ok((stamp, now_owned)) => {
                self.stamp = stamp;
                if delete_orphans {
                    self.owned = now_owned;
                } else {
                    for slug in now_owned {
                        if !self.owned.contains(&slug) {
                            self.owned.push(slug);
                        }
                    }
                }
                self.format_1_figure = None;
                Ok(())
            }
            Err(e) => {
                if let Ok(Some(now)) = ProjectStamp::read(&self.folder)
                    && Some(now) != before
                {
                    self.stamp = now;
                }
                Err(e)
            }
        }
    }

    /// The write of a Draft after a change (ADR 0009): through the same two-writer guard as
    /// [`ProjectFile::save_checked`], but the folders of Figures the Project no longer lists are
    /// kept (still owned), so undoing the removal of a Figure still brings it back whole. The
    /// next [`ProjectFile::save_checked`] deletes them.
    pub fn autosave(&mut self, project: &Project) -> Result<(), IoError> {
        if self.changed_on_disk()? {
            return Err(IoError::ChangedOnDisk(self.folder.clone()));
        }
        self.write(project, false, &mut || Ok(()))
    }

    /// Move the Project folder to `target` (see [`move_project_folder`]) and follow it: the
    /// folder is `target` from now on. The stamp stays valid (it is of the files' contents, not
    /// of where they are), so the two-writer guard is as it was. On an error nothing moved and
    /// this stays as it was.
    pub fn move_to(&mut self, target: &Path) -> Result<Moved, IoError> {
        let moved = move_project_folder(&self.folder, target)?;
        self.folder = target.to_path_buf();
        Ok(moved)
    }
}

#[cfg(feature = "fs")]
/// The slugs of the real folders under `figures/` of `folder` that are not in `owned` and hold a
/// `figure.json` or an image copy, sorted.
fn unlisted_figure_folders(folder: &Path, owned: &[String]) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder.join(FIGURES_DIR)) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let slug = entry.file_name().to_str()?.to_string();
            let path = entry.path();
            // A link to a folder is not one of ours (`remove_orphan_figure_folders` skips it too).
            let real = fs::symlink_metadata(&path).ok()?.is_dir();
            let was_a_figure = path.join(FIGURE_FILE).is_file()
                || path.join("image.png").is_file()
                || path.join("image.jpg").is_file();
            (is_slug(&slug) && !owned.contains(&slug) && real && was_a_figure).then_some(slug)
        })
        .collect();
    found.sort();
    found
}

#[cfg(feature = "fs")]
/// How [`move_project_folder`] got the folder to its new place.
#[derive(Debug)]
pub enum Moved {
    /// One rename (the same volume).
    Renamed,
    /// Copied, then the old folder deleted (another volume). `left_behind` is why the old folder
    /// could not be deleted completely, if it could not: the Project is complete at its new place
    /// either way.
    Copied { left_behind: Option<io::Error> },
}

#[cfg(feature = "fs")]
/// Move the Project folder `from` to `to` (the new folder itself, not the one to move it into),
/// creating the folders above it: a rename when it works, else, as across drives, a copy and
/// then the deletion of `from`. Refused with [`IoError::FolderExists`] when `to` exists (nothing
/// is ever merged or overwritten). When it fails, `from` is whole and nothing is left at `to`.
pub fn move_project_folder(from: &Path, to: &Path) -> Result<Moved, IoError> {
    move_folder_with(from, to, &|from, to| fs::rename(from, to), &copy_folder)
}

#[cfg(feature = "fs")]
/// [`move_project_folder`] with the ways to rename and to copy given (a test makes the rename fail,
/// as across drives, and the copy lose something).
fn move_folder_with(
    from: &Path,
    to: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
    copy: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<Moved, IoError> {
    if to.exists() {
        return Err(IoError::FolderExists(to.to_path_buf()));
    }
    if to.starts_with(from) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a folder cannot be moved into itself",
        )
        .into());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if rename(from, to).is_ok() {
        return Ok(Moved::Renamed);
    }
    // Not one rename: copy into a folder made here (so one that appeared meanwhile is never
    // taken over, nor deleted by the cleanup below), then delete the old one.
    match fs::create_dir(to) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(IoError::FolderExists(to.to_path_buf()));
        }
        Err(e) => return Err(e.into()),
    }
    // The old folder is deleted only once the copy is on disk and has what the old one has.
    if let Err(e) = copy(from, to).and_then(|()| verify_copy(from, to)) {
        let _ = fs::remove_dir_all(to);
        return Err(e.into());
    }
    Ok(Moved::Copied {
        left_behind: fs::remove_dir_all(from).err(),
    })
}

#[cfg(feature = "fs")]
/// Every file and folder under `root` (path relative to it) with the length of a file (`None`:
/// a folder), in path order.
fn listing(root: &Path) -> io::Result<Vec<(PathBuf, Option<u64>)>> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Option<u64>)>) -> io::Result<()> {
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if entry.file_type()?.is_dir() {
                out.push((relative, None));
                walk(root, &path, out)?;
            } else {
                out.push((relative, Some(entry.metadata()?.len())));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

#[cfg(feature = "fs")]
/// Check that the copy `to` of the folder `from` is complete: the two hold the same files and
/// folders with the same file lengths. (Each file was flushed as it was copied.)
fn verify_copy(from: &Path, to: &Path) -> io::Result<()> {
    if listing(from)? == listing(to)? {
        Ok(())
    } else {
        Err(io::Error::other(
            "the copy does not hold the same files as the folder it was made from",
        ))
    }
}

#[cfg(feature = "fs")]
/// Copy what is in the folder `from` into the existing folder `to`, subfolders included.
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir(&target)?;
            copy_folder(&entry.path(), &target)?;
        } else {
            copy_file(&entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(feature = "fs")]
/// Copy the file `from` to the new file `to`: the bytes only (not the attributes, so a read-only
/// source does not make a read-only copy), flushed to the disk before it returns.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    let mut copy = fs::File::create_new(to)?;
    io::copy(&mut source, &mut copy)?;
    copy.sync_all()
}

#[cfg(all(test, feature = "fs"))]
mod tests {
    use std::collections::BTreeMap;
    use std::time::SystemTime;

    use super::*;
    use crate::calibration::{CalibrationPoint, CalibrationSlot::*};
    use crate::export::{export_file_name, save_export};
    use crate::history::History;
    use crate::project::CropRegion;

    fn cp(px: f64, py: f64, value: f64) -> CalibrationPoint {
        CalibrationPoint { px, py, value }
    }

    fn write_png(path: &Path, w: u32, h: u32) {
        image::RgbImage::new(w, h).save(path).unwrap();
    }

    fn sample(dir: &Path) -> (Project, PathBuf) {
        let src = dir.join("fig 3.png");
        write_png(&src, 40, 30);
        Project::create(&src, dir).unwrap()
    }

    /// The folder of a Project's first Figure.
    fn figure_folder(project: &Project, folder: &Path) -> PathBuf {
        project.figures[0].folder(folder)
    }

    #[test]
    fn shared_origin_is_stored_per_figure_and_absent_means_off() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, folder) = sample(tmp.path());
        let figure = &mut p.figures[0];
        figure
            .calibration
            .set_point(X1, cp(5.0, 25.0, 0.0))
            .unwrap();
        figure.calibration.set_shared_origin(true).unwrap();
        p.save(&folder).unwrap();
        let text = fs::read_to_string(figure_folder(&p, &folder).join("figure.json")).unwrap();
        assert!(text.contains("\"shared_origin\": true"), "{text}");
        assert_eq!(Project::open(&folder).unwrap(), p);

        // Off is not written, and a file without the field opens with it off.
        p.figures[0].calibration.set_shared_origin(false).unwrap();
        p.save(&folder).unwrap();
        let text = fs::read_to_string(figure_folder(&p, &folder).join("figure.json")).unwrap();
        assert!(!text.contains("shared_origin"), "{text}");
        assert!(
            !Project::open(&folder).unwrap().figures[0]
                .calibration
                .shared_origin
        );
    }

    #[test]
    fn create_save_open_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, folder) = sample(tmp.path());
        assert_eq!(folder, tmp.path().join("fig 3.digiplot"));
        assert_eq!(p.name, "fig 3");
        assert_eq!(
            (
                p.figures[0].image_file.as_str(),
                p.figures[0].image_width,
                p.figures[0].image_height
            ),
            ("image.png", 40, 30)
        );
        // Format 2: the image copy and figure.json in the Figure folder, nothing else beside
        // project.json.
        let figure_folder = folder.join("figures").join("fig-3");
        assert_eq!(p.figures[0].folder(&folder), figure_folder);
        assert!(p.figures[0].image_path(&figure_folder).is_file());
        assert!(figure_folder.join("figure.json").is_file());
        assert!(!folder.join("image.png").exists());
        assert_eq!(Project::open(&folder).unwrap(), p);

        p.figures[0]
            .calibration
            .set_point(X1, cp(1.0, 2.0, 0.5))
            .unwrap();
        let d = p.figures[0].add_dataset("OH").unwrap();
        p.figures[0].add_point(d, 10.5, 20.25).unwrap();
        p.figures[0]
            .set_crop(Some(CropRegion::new(1.0, 2.0, 3.0, 4.0).unwrap()))
            .unwrap();
        p.figures[0].metadata.figure = Some("Fig. 35".into());
        p.save(&folder).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), p);
        assert!(!folder.join("project.json.tmp").exists());
        assert!(!figure_folder.join("figure.json.tmp").exists());
        assert!(!folder.join("project.v1.json").exists());
    }

    #[test]
    fn folder_can_be_renamed_and_image_loaded() {
        let tmp = tempfile::tempdir().unwrap();
        let (p, folder) = sample(tmp.path());
        let moved = tmp.path().join("renamed.digiplot");
        fs::rename(&folder, &moved).unwrap();
        let q = Project::open(&moved).unwrap();
        assert_eq!(q, p);
        let img = q.figures[0].load_image(&figure_folder(&q, &moved)).unwrap();
        assert_eq!((img.width(), img.height()), (40, 30));
    }

    #[test]
    fn jpeg_is_kept_as_jpg() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("scan.JPEG");
        image::RgbImage::new(8, 6)
            .save_with_format(&src, image::ImageFormat::Jpeg)
            .unwrap();
        let (p, folder) = Project::create(&src, tmp.path()).unwrap();
        assert_eq!(p.figures[0].image_file, "image.jpg");
        assert_eq!(
            (p.figures[0].image_width, p.figures[0].image_height),
            (8, 6)
        );
        assert!(folder.join("figures/scan/image.jpg").is_file());
        assert_eq!(Project::open(&folder).unwrap(), p);
    }

    #[test]
    fn other_formats_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let gif = tmp.path().join("a.gif");
        fs::write(&gif, b"GIF89a").unwrap();
        assert!(matches!(
            Project::create(&gif, tmp.path()),
            Err(IoError::UnsupportedImage(_))
        ));
        // PNG extension, other content.
        let fake = tmp.path().join("b.png");
        fs::write(&fake, b"not an image").unwrap();
        assert!(Project::create(&fake, tmp.path()).is_err());
        assert!(!tmp.path().join("b.digiplot").exists());
        // GIF content under a PNG name.
        let disguised = tmp.path().join("c.png");
        fs::write(&disguised, b"GIF89a     ;").unwrap();
        assert!(Project::create(&disguised, tmp.path()).is_err());
        assert!(!tmp.path().join("c.digiplot").exists());
    }

    #[test]
    fn existing_folder_is_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, _) = sample(tmp.path());
        let src = tmp.path().join("fig 3.png");
        assert!(matches!(
            Project::create(&src, tmp.path()),
            Err(IoError::FolderExists(_))
        ));
    }

    #[test]
    fn missing_image_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let (p, folder) = sample(tmp.path());
        fs::remove_file(figure_folder(&p, &folder).join("image.png")).unwrap();
        let e = Project::open(&folder).unwrap_err();
        assert!(matches!(e, IoError::MissingImage(_)));
        assert!(e.to_string().contains("image.png"));
    }

    #[test]
    fn opening_an_older_project_fills_the_colours() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut p, folder) = sample(tmp.path());
        p.figures[0].add_dataset("A").unwrap();
        p.figures[0].add_dataset("B").unwrap();
        p.figures[0].set_dataset_colour(1, [7, 8, 9]).unwrap();
        p.save(&folder).unwrap();
        // Colours persist.
        assert_eq!(Project::open(&folder).unwrap(), p);
        // A file from before colours: none stored.
        let file = figure_folder(&p, &folder).join("figure.json");
        let mut v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        for d in v["datasets"].as_array_mut().unwrap() {
            d.as_object_mut().unwrap().remove("colour");
        }
        fs::write(&file, v.to_string()).unwrap();
        let opened = Project::open(&folder).unwrap();
        assert_eq!(
            opened.figures[0].datasets[0].colour,
            Some(crate::PALETTE[0])
        );
        assert_eq!(
            opened.figures[0].datasets[1].colour,
            Some(crate::PALETTE[1])
        );
    }

    #[test]
    fn unknown_or_absent_version_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, folder) = sample(tmp.path());
        let file = folder.join("project.json");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"format_version\": 2"));
        fs::write(
            &file,
            text.replace("\"format_version\": 2", "\"format_version\": 99"),
        )
        .unwrap();
        let err = Project::open(&folder).unwrap_err();
        assert!(matches!(err, IoError::UnknownVersion(Some(99))), "{err}");
        assert!(err.to_string().contains("versions 1 and 2"), "{err}");
        fs::write(&file, r#"{"name":"x"}"#).unwrap();
        assert!(matches!(
            Project::open(&folder),
            Err(IoError::UnknownVersion(None))
        ));
        fs::write(&file, "{ nope").unwrap();
        assert!(matches!(
            Project::open(&folder),
            Err(IoError::BadProjectFile(_))
        ));
        fs::remove_file(&file).unwrap();
        assert!(matches!(
            Project::open(&folder),
            Err(IoError::MissingProjectFile(_))
        ));
    }

    #[test]
    fn image_name_must_be_one_of_the_fixed_names() {
        let tmp = tempfile::tempdir().unwrap();
        let (p, folder) = sample(tmp.path());
        p.save(&folder).unwrap();
        let figure_file = folder.join("figures/fig-3/figure.json");
        let text = fs::read_to_string(&figure_file).unwrap();
        fs::write(&figure_file, text.replace("image.png", "../evil.png")).unwrap();
        assert!(matches!(
            Project::open(&folder),
            Err(IoError::BadImageName(_))
        ));
    }

    fn project_file(dir: &Path) -> (ProjectFile, Project, PathBuf) {
        let src = dir.join("fig.png");
        write_png(&src, 40, 30);
        let (file, project) = ProjectFile::create(&src, dir).unwrap();
        let folder = file.folder().to_path_buf();
        (file, project, folder)
    }

    #[test]
    fn checked_save_writes_and_follows_its_own_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut p, folder) = project_file(tmp.path());
        assert!(!file.changed_on_disk().unwrap());
        assert_eq!(file.format(), FORMAT_VERSION);
        p.figures[0].add_dataset("OH").unwrap();
        file.save_checked(&p).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), p);
        // Our own write is not "another writer": a second checked save goes through.
        p.figures[0].add_dataset("H2O2").unwrap();
        file.save_checked(&p).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), p);
        assert!(!file.changed_on_disk().unwrap());
    }

    #[test]
    fn opening_records_the_stamp_of_what_was_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, mut p, folder) = project_file(tmp.path());
        p.figures[0].add_dataset("OH").unwrap();
        p.save(&folder).unwrap();
        let (file, opened) = ProjectFile::open(&folder).unwrap();
        assert_eq!(opened, p);
        assert_eq!(ProjectStamp::read(&folder).unwrap(), Some(file.stamp()));
        assert!(!file.changed_on_disk().unwrap());
    }

    #[test]
    fn checked_save_refuses_when_the_file_changed_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut mine, folder) = project_file(tmp.path());
        // Another writer saves the folder after we opened it.
        let mut theirs = mine.clone();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        assert!(file.changed_on_disk().unwrap());

        mine.figures[0].add_dataset("mine").unwrap();
        let err = file.save_checked(&mine).unwrap_err();
        assert!(
            matches!(&err, IoError::ChangedOnDisk(f) if *f == folder),
            "{err}"
        );
        assert!(err.to_string().contains("Live mode"), "{err}");
        assert!(err.to_string().contains("figure.json"), "{err}");
        // Their file is untouched, and the refusal repeats until the user decides.
        assert_eq!(Project::open(&folder).unwrap(), theirs);
        assert!(matches!(
            file.save_checked(&mine),
            Err(IoError::ChangedOnDisk(_))
        ));
    }

    #[test]
    fn a_change_of_the_same_length_is_noticed() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, p, folder) = project_file(tmp.path());
        let path = folder.join("project.json");
        let text = fs::read_to_string(&path).unwrap();
        let other = text.replace("\"name\": \"fig\"", "\"name\": \"fog\"");
        assert_eq!(text.len(), other.len());
        assert_ne!(text, other);
        fs::write(&path, other).unwrap();
        assert!(matches!(
            file.save_checked(&p),
            Err(IoError::ChangedOnDisk(_))
        ));
    }

    #[test]
    fn a_deleted_project_file_counts_as_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, p, folder) = project_file(tmp.path());
        fs::remove_file(folder.join("project.json")).unwrap();
        assert!(file.changed_on_disk().unwrap());
        assert!(matches!(
            file.save_checked(&p),
            Err(IoError::ChangedOnDisk(_))
        ));
        assert_eq!(ProjectStamp::read(&folder).unwrap(), None);
    }

    #[test]
    fn overwriting_save_takes_over_and_unchecked_save_still_works() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut mine, folder) = project_file(tmp.path());
        let mut theirs = mine.clone();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();

        mine.figures[0].add_dataset("mine").unwrap();
        file.save_overwriting(&mine).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), mine);
        assert!(!file.changed_on_disk().unwrap());
        file.save_checked(&mine).unwrap();

        // The GUI's plain save never looks at the stamp (until ticket 6), but the guard then
        // sees that write as foreign.
        mine.figures[0].add_dataset("more").unwrap();
        mine.save(&folder).unwrap();
        assert!(file.changed_on_disk().unwrap());
    }

    #[test]
    fn reopening_a_folder_gives_a_fresh_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut stale, _, folder) = project_file(tmp.path());
        let (mut fresh, mut p) = ProjectFile::open(&folder).unwrap();
        p.figures[0].add_dataset("OH").unwrap();
        fresh.save_checked(&p).unwrap();
        assert!(stale.changed_on_disk().unwrap());
        assert!(stale.save_checked(&p).is_err());
        let (mut again, p2) = ProjectFile::open(&folder).unwrap();
        again.save_checked(&p2).unwrap();
    }

    /// A 5x3 image whose pixels are all different, so a round trip shows any change.
    fn pasted_image() -> RgbaImage {
        RgbaImage::from_fn(5, 3, |x, y| {
            image::Rgba([x as u8 * 40, y as u8 * 80, 7, 255 - x as u8])
        })
    }

    #[test]
    fn pasted_name_is_the_utc_time() {
        assert_eq!(pasted_name(0), "pasted-19700101-000000");
        // 2026-12-08 11:45:32 UTC.
        assert_eq!(pasted_name(1_796_730_332), "pasted-20261208-114532");
        // A leap day, and the last second of a day.
        assert_eq!(pasted_name(1_709_251_199), "pasted-20240229-235959");
        assert_eq!(pasted_name(951_782_400), "pasted-20000229-000000");
    }

    #[test]
    fn a_pasted_image_becomes_a_project_with_a_png() {
        let tmp = tempfile::tempdir().unwrap();
        let image = pasted_image();
        let (p, folder) = Project::create_pasted(&image, tmp.path(), 1_796_730_332).unwrap();
        assert_eq!(folder, tmp.path().join("pasted-20261208-114532.digiplot"));
        assert_eq!(p.name, "pasted-20261208-114532");
        assert_eq!(
            (
                p.figures[0].image_file.as_str(),
                p.figures[0].image_width,
                p.figures[0].image_height
            ),
            ("image.png", 5, 3)
        );
        assert_eq!(Project::open(&folder).unwrap(), p);
        // The PNG holds exactly the pasted pixels.
        let png_path = folder.join("figures/pasted-20261208-114532/image.png");
        let png = image::open(&png_path).unwrap().to_rgba8();
        assert_eq!(png, image);
        assert_eq!(
            image::ImageReader::open(&png_path)
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .format(),
            Some(image::ImageFormat::Png)
        );
        assert!(!folder.join("project.json.tmp").exists());
    }

    #[test]
    fn two_pastes_in_one_second_get_their_own_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let image = pasted_image();
        let (a, fa) = Project::create_pasted(&image, tmp.path(), 100).unwrap();
        let (b, fb) = Project::create_pasted(&image, tmp.path(), 100).unwrap();
        let (c, fc) = Project::create_pasted(&image, tmp.path(), 100).unwrap();
        assert_eq!(a.name, "pasted-19700101-000140");
        assert_eq!(b.name, "pasted-19700101-000140-2");
        assert_eq!(c.name, "pasted-19700101-000140-3");
        assert!(fa != fb && fb != fc && fa.is_dir() && fb.is_dir() && fc.is_dir());
        assert_eq!(Project::open(&fb).unwrap(), b);
    }

    #[test]
    fn a_failed_paste_leaves_no_folder() {
        let tmp = tempfile::tempdir().unwrap();
        // A 0x0 image cannot be encoded as a PNG.
        let empty = RgbaImage::new(0, 0);
        assert!(Project::create_pasted(&empty, tmp.path(), 5).is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
        // The folder of a named paste is never overwritten.
        let (_, folder) = Project::create_from_image(&pasted_image(), "mine", tmp.path()).unwrap();
        assert!(matches!(
            Project::create_from_image(&pasted_image(), "mine", tmp.path()),
            Err(IoError::FolderExists(_))
        ));
        assert!(folder.join("figures/mine/image.png").is_file());
    }

    #[test]
    fn a_pasted_project_file_has_a_fresh_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, project) = ProjectFile::create_pasted(&pasted_image(), tmp.path(), 9).unwrap();
        assert!(!file.changed_on_disk().unwrap());
        let (again, reopened) = ProjectFile::open(file.folder()).unwrap();
        assert_eq!(reopened, project);
        assert_eq!(again.stamp(), file.stamp());
    }

    #[test]
    fn dropped_paths_are_classified() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let touch = |name: &str| {
            let path = dir.join(name);
            fs::write(&path, b"x").unwrap();
            path
        };
        for name in ["a.png", "b.PNG", "c.jpg", "d.JPEG"] {
            let path = touch(name);
            assert_eq!(
                classify_dropped(&path),
                Dropped::Image(path.clone()),
                "{name}"
            );
        }
        for name in ["e.gif", "f.txt", "g", "h.json"] {
            let path = touch(name);
            assert_eq!(
                classify_dropped(&path),
                Dropped::Unsupported(path.clone()),
                "{name}"
            );
        }
        // A folder named like a Project (even without project.json: opening says what is wrong),
        // or holding a project.json, is a Project; another folder is not.
        let named = dir.join("fig.digiplot");
        fs::create_dir(&named).unwrap();
        assert_eq!(classify_dropped(&named), Dropped::Project(named.clone()));
        let upper = dir.join("FIG2.DIGIPLOT");
        fs::create_dir(&upper).unwrap();
        assert_eq!(classify_dropped(&upper), Dropped::Project(upper.clone()));
        let renamed = dir.join("renamed");
        fs::create_dir(&renamed).unwrap();
        assert_eq!(
            classify_dropped(&renamed),
            Dropped::Unsupported(renamed.clone())
        );
        fs::write(renamed.join("project.json"), b"{}").unwrap();
        assert_eq!(
            classify_dropped(&renamed),
            Dropped::Project(renamed.clone())
        );
        // Its project.json stands for the folder.
        assert_eq!(
            classify_dropped(&named.join("project.json")),
            Dropped::Project(named.clone())
        );
        assert_eq!(
            classify_dropped(&renamed.join("PROJECT.JSON")),
            Dropped::Project(renamed.clone())
        );
        // A folder named like an image is not one; a missing path is nothing.
        let odd = dir.join("odd.png");
        fs::create_dir(&odd).unwrap();
        assert_eq!(classify_dropped(&odd), Dropped::Unsupported(odd.clone()));
        let gone = dir.join("gone.png");
        assert_eq!(classify_dropped(&gone), Dropped::Unsupported(gone.clone()));
    }

    #[test]
    fn a_dropped_image_and_its_project_agree_with_create() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fig.png");
        write_png(&src, 6, 4);
        assert_eq!(classify_dropped(&src), Dropped::Image(src.clone()));
        let (_, folder) = Project::create(&src, tmp.path()).unwrap();
        assert_eq!(classify_dropped(&folder), Dropped::Project(folder.clone()));
        assert_eq!(
            classify_dropped(&folder.join("project.json")),
            Dropped::Project(folder.clone())
        );
    }

    #[test]
    fn an_image_of_a_taken_name_gets_a_numbered_project() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fig.png");
        write_png(&src, 6, 4);
        let (a, fa) = Project::create_available(&src, tmp.path()).unwrap();
        let (b, fb) = Project::create_available(&src, tmp.path()).unwrap();
        let (fc, c) = ProjectFile::create_available(&src, tmp.path()).unwrap();
        assert_eq!(fa, tmp.path().join("fig.digiplot"));
        assert_eq!(fb, tmp.path().join("fig-2.digiplot"));
        assert_eq!(c.name, "fig-3");
        assert_eq!((a.name.as_str(), b.name.as_str()), ("fig", "fig-2"));
        assert_eq!(fc.folder(), tmp.path().join("fig-3.digiplot"));
        assert_eq!(Project::open(&fb).unwrap(), b);
        // The exact create still refuses, and a bad image is no reason to count on.
        assert!(matches!(
            Project::create(&src, tmp.path()),
            Err(IoError::FolderExists(_))
        ));
        let fake = tmp.path().join("bad.png");
        fs::write(&fake, b"not an image").unwrap();
        assert!(Project::create_available(&fake, tmp.path()).is_err());
        assert!(!tmp.path().join("bad.digiplot").exists());
        assert!(!tmp.path().join("bad-2.digiplot").exists());
    }

    #[test]
    fn a_taken_folder_is_never_removed_by_a_failed_create() {
        let tmp = tempfile::tempdir().unwrap();
        let taken = tmp.path().join("mine.digiplot");
        fs::create_dir(&taken).unwrap();
        fs::write(taken.join("keep.txt"), b"x").unwrap();
        let result = Project::create_from_image(&pasted_image(), "mine", tmp.path());
        assert!(matches!(result, Err(IoError::FolderExists(_))));
        assert!(taken.join("keep.txt").is_file());
        // Used up all the suffixes: the error is the last folder's, and nothing is removed.
        for n in 2..=MAX_PASTED_SUFFIX {
            fs::create_dir(tmp.path().join(format!("mine-{n}.digiplot"))).unwrap();
        }
        let src = tmp.path().join("mine.png");
        write_png(&src, 3, 3);
        assert!(matches!(
            Project::create_available(&src, tmp.path()),
            Err(IoError::FolderExists(_))
        ));
        assert!(taken.join("keep.txt").is_file());
        assert!(tmp.path().join("mine-99.digiplot").is_dir());
    }

    /// What format 1 wrote before Projects held Figures (made by that build: a Project from
    /// `Fig 3.png` with one Dataset, one Point and the metadata figure `Fig. 3`).
    const FORMAT_1_TEXT: &str = r#"{
  "format_version": 1,
  "name": "Fig 3",
  "image_file": "image.png",
  "image_width": 8,
  "image_height": 6,
  "crop": null,
  "calibration": {
    "x_scale": "linear",
    "y_scale": "linear",
    "x1": null,
    "x2": null,
    "y1": null,
    "y2": null,
    "rotation_correction": false
  },
  "datasets": [
    {
      "name": "OH",
      "points": [
        {
          "px": 2.5,
          "py": 3.0
        }
      ],
      "colour": [
        230,
        25,
        75
      ]
    }
  ],
  "metadata": {
    "paper": null,
    "page": null,
    "source": null,
    "figure": "Fig. 3",
    "record_type": null,
    "x_condition": null,
    "x_unit": null,
    "y_unit": null,
    "note": null,
    "snap_x": []
  }
}"#;

    /// The `project.json` format 2 writes for the Project of [`FORMAT_1_TEXT`].
    const FORMAT_2_PROJECT_TEXT: &str = r#"{
  "format_version": 2,
  "name": "Fig 3",
  "shared": {
    "paper": null,
    "source": null,
    "record_type": null,
    "x_condition": null,
    "x_unit": null,
    "y_unit": null
  },
  "figures": [
    {
      "slug": "fig-3"
    }
  ]
}"#;

    /// The `figure.json` of the Figure of [`FORMAT_1_TEXT`]: that file without its format
    /// version and Project name.
    fn format_2_figure_text() -> String {
        let text = FORMAT_1_TEXT.replace("  \"format_version\": 1,\n  \"name\": \"Fig 3\",\n", "");
        assert_ne!(text, FORMAT_1_TEXT);
        text
    }

    #[test]
    fn a_project_is_written_as_format_2() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("Fig 3.png");
        write_png(&src, 8, 6);
        let (mut project, folder) = Project::create(&src, tmp.path()).unwrap();
        let figure = &mut project.figures[0];
        let a = figure.add_dataset("OH").unwrap();
        figure.add_point(a, 2.5, 3.0).unwrap();
        figure.metadata.figure = Some("Fig. 3".into());
        project.save(&folder).unwrap();
        let text = fs::read_to_string(folder.join("project.json")).unwrap();
        assert_eq!(text, FORMAT_2_PROJECT_TEXT);
        let figure_text = fs::read_to_string(folder.join("figures/fig-3/figure.json")).unwrap();
        assert_eq!(figure_text, format_2_figure_text());

        // Reading it gives the same Project back, and writing that again the same bytes.
        let reopened = Project::open(&folder).unwrap();
        assert_eq!(reopened, project);
        let again = tmp.path().join("again.digiplot");
        fs::create_dir(&again).unwrap();
        copy_images(&reopened, &folder, &again);
        reopened.save(&again).unwrap();
        assert_eq!(
            fs::read_to_string(again.join("project.json")).unwrap(),
            text
        );
        assert_eq!(
            fs::read_to_string(again.join("figures/fig-3/figure.json")).unwrap(),
            figure_text
        );
    }

    #[test]
    fn a_format_1_file_opens_as_a_project_of_one_figure_named_after_the_old_project() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("old.digiplot");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("image.jpg"), b"").unwrap();
        let file = folder.join("project.json");
        let read = |name: &str| {
            let text = FORMAT_1_TEXT
                .replace("\"name\": \"Fig 3\"", &format!("\"name\": {name:?}"))
                .replace("image.png", "image.jpg");
            fs::write(&file, text).unwrap();
            ProjectFile::open(&folder).unwrap()
        };

        let (opened, project) = read("My Scan 2");
        assert_eq!(project.name, "My Scan 2");
        assert_eq!(project.figures.len(), 1);
        assert_eq!(project.shared, crate::SharedMetadata::default());
        let figure = &project.figures[0];
        assert_eq!(figure.slug, "my-scan-2");
        assert_eq!(
            (
                figure.image_file.as_str(),
                figure.image_width,
                figure.image_height
            ),
            ("image.jpg", 8, 6)
        );
        assert_eq!(figure.datasets[0].name, "OH");
        assert_eq!(figure.metadata.figure.as_deref(), Some("Fig. 3"));
        // Until a save migrates it, the Figure's files are in the Project folder.
        assert_eq!(opened.format(), 1);
        assert_eq!(opened.figure_folder(figure), folder);
        assert_eq!(
            figure.image_path(&opened.figure_folder(figure)),
            folder.join("image.jpg")
        );

        // A name with no letter or digit: the slug is the image's stem.
        assert_eq!(read("图").1.figures[0].slug, "image");
    }

    #[test]
    fn a_new_project_names_its_figure_after_the_image() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("Fig. 7 (b).png");
        write_png(&src, 4, 4);
        let (project, folder) = Project::create(&src, tmp.path()).unwrap();
        assert_eq!(project.name, "Fig. 7 (b)");
        assert_eq!(project.figures[0].slug, "fig-7-b");
        assert!(folder.join("figures/fig-7-b/image.png").is_file());
        let (pasted, _) = Project::create_pasted(&pasted_image(), tmp.path(), 0).unwrap();
        assert_eq!(pasted.figures[0].slug, "pasted-19700101-000000");
        // Without a letter or digit in the name, the image file's stem.
        let (named, folder) =
            Project::create_from_image(&pasted_image(), "图", tmp.path()).unwrap();
        assert_eq!(named.figures[0].slug, "image");
        assert!(folder.join("figures/image/image.png").is_file());
    }

    /// Every file and folder under `folder`, with the bytes and modification time of the files.
    fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Option<(Vec<u8>, SystemTime)>> {
        let mut out = BTreeMap::new();
        let mut todo = vec![folder.to_path_buf()];
        while let Some(dir) = todo.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(folder).unwrap().to_path_buf();
                if path.is_dir() {
                    todo.push(path);
                    out.insert(relative, None);
                } else {
                    let modified = fs::metadata(&path).unwrap().modified().unwrap();
                    out.insert(relative, Some((fs::read(&path).unwrap(), modified)));
                }
            }
        }
        out
    }

    /// The image copy of the format-1 folders below: an 8 x 6 PNG whose pixels differ.
    fn format_1_image() -> RgbaImage {
        RgbaImage::from_fn(8, 6, |x, y| {
            image::Rgba([x as u8 * 30, y as u8 * 40, 9, 255])
        })
    }

    /// A format-1 Project folder `<name>.digiplot` in `dir` holding [`FORMAT_1_TEXT`], its image
    /// copy and what format 1 left beside them: the Export and Overlay (`fig-3.*`), the Export
    /// of an earlier figure name (`old-name.json`), one of a Figure named `figure`, and files
    /// that are no Exports (`notes.txt`, `My notes.json`, a folder `extra/`).
    fn format_1_folder(dir: &Path, name: &str) -> PathBuf {
        let folder = dir.join(format!("{name}.digiplot"));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("project.json"), FORMAT_1_TEXT).unwrap();
        format_1_image().save(folder.join("image.png")).unwrap();
        for (file, text) in [
            ("fig-3.json", "the export\n"),
            ("fig-3.overlay.png", "the overlay"),
            ("old-name.json", "an export of an earlier figure name\n"),
            ("figure.json", "the export of a Figure named `figure`\n"),
            ("notes.txt", "the user's notes"),
            ("My notes.json", "{}"),
        ] {
            fs::write(folder.join(file), text).unwrap();
        }
        fs::create_dir(folder.join("extra")).unwrap();
        fs::write(folder.join("extra/keep.txt"), "kept").unwrap();
        folder
    }

    /// The folder `format_1_folder` made, migrated to format 2: `project.json` replaced, the old
    /// one kept as `project.v1.json`, the image copy and the Exports in `figures/fig-3/` with their
    /// bytes, the other files where they were. `leftover_image`: the image copy may still be in
    /// the Project folder (its removal failed after the save was done).
    fn assert_migrated(folder: &Path, leftover_image: bool) {
        let read = |path: &str| fs::read(folder.join(path)).unwrap();
        assert_eq!(read("project.json"), FORMAT_2_PROJECT_TEXT.as_bytes());
        assert_eq!(read("project.v1.json"), FORMAT_1_TEXT.as_bytes());
        assert_eq!(
            read("figures/fig-3/figure.json"),
            format_2_figure_text().as_bytes()
        );
        let image = image::open(folder.join("figures/fig-3/image.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(image, format_1_image());
        for (file, moved, text) in [
            ("fig-3.json", "fig-3.json", "the export\n"),
            ("fig-3.overlay.png", "fig-3.overlay.png", "the overlay"),
            (
                "old-name.json",
                "old-name.json",
                "an export of an earlier figure name\n",
            ),
            (
                "figure.json",
                "figure-export.json",
                "the export of a Figure named `figure`\n",
            ),
        ] {
            assert_eq!(read(&format!("figures/fig-3/{moved}")), text.as_bytes());
            assert!(!folder.join(file).exists(), "{file} was moved");
        }
        assert_eq!(read("notes.txt"), b"the user's notes");
        assert_eq!(read("My notes.json"), b"{}");
        assert_eq!(read("extra/keep.txt"), b"kept");
        assert_eq!(folder.join("image.png").exists(), leftover_image);
        for tmp in ["project.json.tmp", "project.v1.json.tmp"] {
            assert!(!folder.join(tmp).exists(), "{tmp}");
        }
        assert!(!folder.join("figures/fig-3/figure.json.tmp").exists());
    }

    #[test]
    fn opening_a_format_1_folder_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let before = snapshot(&folder);

        let project = Project::open(&folder).unwrap();
        let (file, opened) = ProjectFile::open(&folder).unwrap();
        assert_eq!(opened, project);
        assert_eq!(file.format(), 1);
        assert!(!file.changed_on_disk().unwrap());
        assert_eq!(ProjectStamp::read(&folder).unwrap(), Some(file.stamp()));
        assert_eq!(file.figure_folder(&project.figures[0]), folder);
        project.figures[0]
            .load_image(&file.figure_folder(&project.figures[0]))
            .unwrap();

        assert_eq!(snapshot(&folder), before, "opening wrote nothing");
    }

    #[test]
    fn the_next_save_migrates_a_format_1_folder_and_keeps_project_v1_json() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let (mut file, project) = ProjectFile::open(&folder).unwrap();

        file.save_checked(&project).unwrap();
        assert_migrated(&folder, false);
        assert_eq!(file.format(), FORMAT_VERSION);
        assert!(!file.changed_on_disk().unwrap());
        let figure = &project.figures[0];
        assert_eq!(file.figure_folder(figure), folder.join("figures/fig-3"));

        // It opens as format 2, equal; the next save is a plain format-2 save.
        let (reopened_file, reopened) = ProjectFile::open(&folder).unwrap();
        assert_eq!(reopened, project);
        assert_eq!(reopened_file.format(), FORMAT_VERSION);
        assert_eq!(reopened_file.stamp(), file.stamp());
        let mut changed = reopened.clone();
        changed.figures[0].add_dataset("H2O2").unwrap();
        file.save_checked(&changed).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), changed);
        assert_eq!(
            fs::read(folder.join("project.v1.json")).unwrap(),
            FORMAT_1_TEXT.as_bytes()
        );
    }

    #[test]
    fn an_unchecked_save_migrates_too() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let project = Project::open(&folder).unwrap();
        project.save(&folder).unwrap();
        assert_migrated(&folder, false);
        assert_eq!(Project::open(&folder).unwrap(), project);
    }

    #[test]
    fn a_failure_at_any_step_of_a_migration_leaves_a_folder_that_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let mut step = 0;
        loop {
            let folder = format_1_folder(tmp.path(), &format!("step-{step}"));
            let (mut file, project) = ProjectFile::open(&folder).unwrap();
            let mut calls = 0;
            let result = file.save_checked_with(&project, &mut || {
                calls += 1;
                if calls == step + 1 {
                    Err(io::Error::other("stopped here"))
                } else {
                    Ok(())
                }
            });
            let stopped = calls > step;

            // The folder opens as it is now, as format 1 or 2, with the same Project.
            let (opened, reopened) = ProjectFile::open(&folder).unwrap();
            assert_eq!(reopened, project, "step {step}");
            match &result {
                Err(e) => {
                    assert!(stopped && e.to_string().contains("stopped here"), "{e}");
                    assert_eq!(opened.format(), 1, "step {step}");
                    assert_eq!(
                        fs::read(folder.join("project.json")).unwrap(),
                        FORMAT_1_TEXT.as_bytes()
                    );
                    assert!(folder.join("image.png").is_file(), "step {step}");
                }
                // Stopped once the save was done (removing the old image copy): a success.
                Ok(()) => assert_eq!(opened.format(), FORMAT_VERSION, "step {step}"),
            }
            assert!(!folder.join("project.json.tmp").exists(), "step {step}");

            // Saving again through the same ProjectFile is not refused as a change on disk, and
            // completes the migration.
            file.save_checked(&project).unwrap();
            assert_migrated(&folder, stopped && result.is_ok());
            assert_eq!(Project::open(&folder).unwrap(), project);
            if !stopped {
                break;
            }
            step += 1;
        }
        // figure.json, the image, 4 Exports, project.v1.json, project.json, the old image.
        assert_eq!(step, 9);
    }

    #[test]
    fn a_file_error_mid_migration_leaves_a_format_1_folder_and_a_retry_completes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        // A folder where an Export must go: moving it fails.
        let blocker = folder.join("figures/fig-3/old-name.json");
        fs::create_dir_all(&blocker).unwrap();
        fs::write(blocker.join("inside.txt"), "x").unwrap();

        let err = file.save_checked(&project).unwrap_err();
        assert!(matches!(err, IoError::Io(_)), "{err}");
        let (opened, reopened) = ProjectFile::open(&folder).unwrap();
        assert_eq!((opened.format(), reopened), (1, project.clone()));
        assert_eq!(
            fs::read(folder.join("project.json")).unwrap(),
            FORMAT_1_TEXT.as_bytes()
        );

        fs::remove_dir_all(&blocker).unwrap();
        file.save_checked(&project).unwrap();
        assert_migrated(&folder, false);
    }

    #[test]
    fn an_old_figure_json_export_never_replaces_a_newer_figure_export_json() {
        let tmp = tempfile::tempdir().unwrap();
        // A format-1 Project whose Figure is named `figure`: an older build exported it as
        // `figure.json` and `figure.overlay.png`.
        let format_1 = |name: &str| {
            let folder = tmp.path().join(format!("{name}.digiplot"));
            fs::create_dir(&folder).unwrap();
            let text = FORMAT_1_TEXT
                .replace("\"name\": \"Fig 3\"", "\"name\": \"figure\"")
                .replace("\"figure\": \"Fig. 3\"", "\"figure\": null");
            fs::write(folder.join("project.json"), text).unwrap();
            format_1_image().save(folder.join("image.png")).unwrap();
            fs::write(folder.join("figure.json"), "old export").unwrap();
            fs::write(folder.join("figure.overlay.png"), "old overlay").unwrap();
            folder
        };
        let read = |path: PathBuf| fs::read_to_string(path).unwrap();

        // This build exported it too before saving: `figure-export.*` beside the old files.
        let folder = format_1("both");
        fs::write(folder.join("figure-export.json"), "new export").unwrap();
        fs::write(folder.join("figure-export.overlay.png"), "new overlay").unwrap();
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        assert_eq!(export_file_name(&project.figures[0]), "figure-export.json");
        file.save_checked(&project).unwrap();
        let target = folder.join("figures/figure");
        assert_eq!(read(target.join("figure-export.json")), "new export");
        assert_eq!(
            read(target.join("figure-export.overlay.png")),
            "new overlay"
        );
        // The older files stay where they were, and the Figure's own file is untouched by them.
        assert_eq!(read(folder.join("figure.json")), "old export");
        assert_eq!(read(folder.join("figure.overlay.png")), "old overlay");
        assert_eq!(Project::open(&folder).unwrap(), project);

        // The newer Export already in the Figure folder (an earlier, failed save moved it): the
        // old one is not moved over it either; the old Overlay, with no newer one, is.
        let folder = format_1("retried");
        let target = folder.join("figures/figure");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("figure-export.json"), "new export").unwrap();
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        file.save_checked(&project).unwrap();
        assert_eq!(read(target.join("figure-export.json")), "new export");
        assert_eq!(read(folder.join("figure.json")), "old export");
        assert_eq!(
            read(target.join("figure-export.overlay.png")),
            "old overlay"
        );
        assert!(!folder.join("figure.overlay.png").exists());
        assert_eq!(Project::open(&folder).unwrap(), project);
    }

    /// The format-1 file of [`format_1_folder`] with the Project name edited by hand, so the slug
    /// it gives (`other-name`) is no longer that of the Project's Figure (`fig-3`).
    fn renamed_format_1_text() -> String {
        let text = FORMAT_1_TEXT.replace("\"name\": \"Fig 3\"", "\"name\": \"Other Name\"");
        assert_ne!(text, FORMAT_1_TEXT);
        text
    }

    #[test]
    fn an_overwrite_migrates_the_figure_its_project_file_opened_whatever_the_name_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        // Another writer edits the name: its slug is no Figure's of this Project.
        let edited = renamed_format_1_text();
        fs::write(folder.join("project.json"), &edited).unwrap();
        assert!(matches!(
            file.save_checked(&project),
            Err(IoError::ChangedOnDisk(_))
        ));

        // The user overwrites: the image and Exports go to the Figure this window opened.
        file.save_overwriting(&project).unwrap();
        assert_eq!(
            fs::read(folder.join("project.v1.json")).unwrap(),
            edited.as_bytes()
        );
        assert!(folder.join("figures/fig-3/image.png").is_file());
        assert!(folder.join("figures/fig-3/fig-3.json").is_file());
        assert!(!folder.join("image.png").exists());
        assert_eq!(Project::open(&folder).unwrap(), project);
    }

    #[test]
    fn a_migration_that_would_leave_a_figure_without_its_image_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let project = Project::open(&folder).unwrap();
        // The unchecked save knows only what the file on disk says, and it names another Figure.
        fs::write(folder.join("project.json"), renamed_format_1_text()).unwrap();
        let before = snapshot(&folder);
        let err = project.save(&folder).unwrap_err();
        assert!(
            matches!(&err, IoError::UnmatchedFormat1Figure(s) if s == "other-name"),
            "{err}"
        );
        assert!(err.to_string().contains("nothing was saved"), "{err}");
        assert_eq!(snapshot(&folder), before, "nothing written");
        assert_eq!(Project::open(&folder).unwrap().name, "Other Name");

        // A Figure with its image copy in its folder already needs nothing from the format-1
        // files: the save goes through and leaves them where they are.
        let figure_folder = folder.join("figures/fig-3");
        fs::create_dir_all(&figure_folder).unwrap();
        format_1_image()
            .save(figure_folder.join("image.png"))
            .unwrap();
        project.save(&folder).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), project);
        assert!(folder.join("image.png").is_file() && folder.join("fig-3.json").is_file());
    }

    /// A Figure `slug` with its own image copy in its folder of `folder`, calibrated, with one
    /// Dataset `dataset` of two Points, a Crop region and a metadata figure name.
    fn second_figure(folder: &Path, slug: &str, dataset: &str) -> Figure {
        let mut figure = Figure::new(slug);
        figure.image_file = "image.jpg".into();
        (figure.image_width, figure.image_height) = (12, 9);
        let figure_folder = figure.folder(folder);
        fs::create_dir_all(&figure_folder).unwrap();
        image::RgbImage::new(12, 9)
            .save_with_format(figure_folder.join("image.jpg"), image::ImageFormat::Jpeg)
            .unwrap();
        let c = &mut figure.calibration;
        c.set_point(X1, cp(1.0, 8.0, 0.0)).unwrap();
        c.set_point(X2, cp(11.0, 8.0, 10.0)).unwrap();
        c.set_point(Y1, cp(1.0, 8.0, 0.0)).unwrap();
        c.set_point(Y2, cp(1.0, 1.0, 7.0)).unwrap();
        let d = figure.add_dataset(dataset).unwrap();
        figure.add_point(d, 3.0, 4.0).unwrap();
        figure.add_point(d, 6.5, 2.25).unwrap();
        figure
            .set_crop(Some(CropRegion::new(0.5, 0.5, 11.0, 8.0).unwrap()))
            .unwrap();
        figure.metadata.figure = Some("Fig. 2b".into());
        figure
    }

    /// A saved Project of two Figures, `fig-3` then `a-second` (not in name order).
    fn two_figures(dir: &Path) -> (Project, PathBuf) {
        let (mut project, folder) = sample(dir);
        let d = project.figures[0].add_dataset("OH").unwrap();
        project.figures[0].add_point(d, 5.0, 6.0).unwrap();
        project
            .figures
            .push(second_figure(&folder, "a-second", "H2O2"));
        project.shared.paper = Some("Doe2020".into());
        project.shared.x_unit = Some("Gy".into());
        project.save(&folder).unwrap();
        (project, folder)
    }

    fn file_of(dir: &Path) -> (ProjectFile, History, PathBuf) {
        let src = dir.join("fig 3.png");
        write_png(&src, 40, 30);
        let (file, project) = ProjectFile::create(&src, dir).unwrap();
        let folder = file.folder().to_path_buf();
        (file, History::new(project), folder)
    }

    /// Add the image `name` (PNG, 20 x 10) as a new Figure of `history`, as the UI does.
    fn add_image(file: &mut ProjectFile, history: &mut History, dir: &Path, name: &str) -> usize {
        let src = dir.join(name);
        write_png(&src, 20, 10);
        let figure = file.new_figure_from_file(history.project(), &src).unwrap();
        crate::ops::add_figure(history, figure).unwrap()
    }

    #[test]
    fn a_new_figure_copies_its_image_into_a_folder_with_a_unique_slug() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        crate::ops::set_shared_field(&mut h, crate::MetaField::Paper, "Doe2020").unwrap();

        // Same stem as the first Figure (`fig 3` is slug `fig-3`), twice.
        let second = add_image(&mut file, &mut h, tmp.path(), "fig 3.png");
        let third = add_image(&mut file, &mut h, tmp.path(), "fig 3.png");
        assert_eq!((second, third), (1, 2));
        let slugs: Vec<&str> = h
            .project()
            .figures
            .iter()
            .map(|f| f.slug.as_str())
            .collect();
        assert_eq!(slugs, ["fig-3", "fig-3-2", "fig-3-3"]);
        for figure in &h.project().figures[1..] {
            let figure_folder = folder.join("figures").join(&figure.slug);
            assert_eq!(file.figure_folder(figure), figure_folder);
            assert_eq!(figure.image_file, "image.png");
            assert_eq!((figure.image_width, figure.image_height), (20, 10));
            assert_eq!(figure.load_image(&figure_folder).unwrap().width(), 20);
            // The Shared metadata was copied.
            assert_eq!(figure.metadata.paper.as_deref(), Some("Doe2020"));
        }
        // The copy is the file's bytes, not a re-encoding.
        assert_eq!(
            fs::read(folder.join("figures/fig-3-2/image.png")).unwrap(),
            fs::read(tmp.path().join("fig 3.png")).unwrap()
        );

        // Saved, it reopens equal.
        file.save_checked(h.project()).unwrap();
        assert_eq!(&ProjectFile::open(&folder).unwrap().1, h.project());
    }

    #[test]
    fn a_new_figure_from_an_image_in_memory_is_written_as_png() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        let image = RgbaImage::new(12, 7);
        let figure = file
            .new_figure_from_image(h.project(), &image, "pasted-20260101-000000")
            .unwrap();
        assert_eq!(figure.slug, "pasted-20260101-000000");
        assert_eq!(
            (
                figure.image_file.as_str(),
                figure.image_width,
                figure.image_height
            ),
            ("image.png", 12, 7)
        );
        assert!(figure.image_path(&figure.folder(&folder)).is_file());
        crate::ops::add_figure(&mut h, figure).unwrap();
        // A name with no letter or digit still gives a slug.
        let figure = file
            .new_figure_from_image(h.project(), &image, "图")
            .unwrap();
        assert_eq!(figure.slug, "image");
    }

    #[test]
    fn an_image_that_is_refused_leaves_no_folder_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, h, folder) = file_of(tmp.path());
        let before = snapshot(&folder);
        let gif = tmp.path().join("a.gif");
        fs::write(&gif, b"GIF89a").unwrap();
        assert!(matches!(
            file.new_figure_from_file(h.project(), &gif),
            Err(IoError::UnsupportedImage(_))
        ));
        let fake = tmp.path().join("b.png");
        fs::write(&fake, b"not an image").unwrap();
        assert!(file.new_figure_from_file(h.project(), &fake).is_err());
        assert_eq!(snapshot(&folder), before);
    }

    #[test]
    fn a_slug_never_takes_over_a_folder_that_a_removed_figure_still_has() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        add_image(&mut file, &mut h, tmp.path(), "other.png");
        let image = folder.join("figures/other/image.png");
        let bytes = fs::read(&image).unwrap();
        crate::ops::remove_figure(&mut h, 1).unwrap();

        // `other` is free in the model but its folder is still there until a Save.
        let again = add_image(&mut file, &mut h, tmp.path(), "other.png");
        assert_eq!(h.project().figures[again].slug, "other-2");
        assert_eq!(fs::read(&image).unwrap(), bytes);
        // So the undo of both steps brings the removed Figure back with its own image.
        assert!(h.undo() && h.undo());
        assert_eq!(h.project().figures[1].slug, "other");
        assert!(file.has_images(h.project()));
    }

    #[test]
    fn a_removed_figure_keeps_its_folder_until_save_and_an_undo_before_then_restores_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        let second = add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.save_checked(h.project()).unwrap();
        let second_folder = folder.join("figures/second");
        assert!(second_folder.join("figure.json").is_file());

        let removed = crate::ops::remove_figure(&mut h, second).unwrap();
        assert_eq!(removed.slug, "second");
        // Removed in the model, not on disk.
        assert_eq!(h.project().figures.len(), 1);
        assert!(second_folder.join("image.png").is_file());
        assert!(second_folder.join("figure.json").is_file());

        // Undo before the Save: the Figure is back and so are its files.
        assert_eq!(h.undo_step().unwrap().figure, Some(second));
        assert_eq!(h.project().figures[second], removed);
        assert!(file.has_images(h.project()));
        file.save_checked(h.project()).unwrap();
        assert_eq!(&Project::open(&folder).unwrap(), h.project());

        // Remove again and save: the folder goes with the Save, the other Figure stays.
        crate::ops::remove_figure(&mut h, second).unwrap();
        assert!(second_folder.is_dir());
        file.save_checked(h.project()).unwrap();
        assert!(!second_folder.exists());
        assert!(folder.join("figures/fig-3/figure.json").is_file());
        assert_eq!(&Project::open(&folder).unwrap(), h.project());
    }

    #[test]
    fn after_a_save_deleted_a_folder_the_history_forgets_the_steps_that_need_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        let second = add_image(&mut file, &mut h, tmp.path(), "second.png");
        crate::ops::rename_figure(&mut h, 0, "First").unwrap();
        crate::ops::remove_figure(&mut h, second).unwrap();
        crate::ops::rename_figure(&mut h, 0, "Primary").unwrap();
        file.save_checked(h.project()).unwrap();
        assert!(!folder.join("figures/second").exists());

        // Without the prune an undo would bring back a Figure with no image.
        let mut unpruned = h.clone();
        assert!(unpruned.undo() && unpruned.undo());
        assert!(!file.has_images(unpruned.project()));

        h.prune(|p| file.has_images(p));
        // The rename after the removal can still be undone; the removal itself cannot.
        assert!(h.undo());
        assert_eq!(
            h.project().figures[0].metadata.figure.as_deref(),
            Some("First")
        );
        assert!(!h.can_undo());
        assert!(file.has_images(h.project()));
    }

    #[test]
    fn an_add_that_was_undone_leaves_a_folder_that_the_next_save_deletes() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        assert!(h.undo());
        assert_eq!(h.project().figures.len(), 1);
        // Before the Save the add can still be redone with its image.
        assert!(folder.join("figures/second/image.png").is_file());
        file.save_checked(h.project()).unwrap();
        assert!(!folder.join("figures/second").exists());
        assert!(folder.join("figures/fig-3").is_dir());
    }

    /// A folder like a Figure's, made by someone else (another writer on the same Project folder).
    fn foreign_figure(folder: &Path, slug: &str) {
        let dir = folder.join("figures").join(slug);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("figure.json"), "{}").unwrap();
        fs::write(dir.join("image.png"), "theirs").unwrap();
    }

    #[test]
    fn a_save_deletes_only_the_folders_its_project_file_owns() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        let second = add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.save_checked(h.project()).unwrap();

        // Another writer adds Figure folders (and a user keeps things there); this one removes
        // its own.
        foreign_figure(&folder, "theirs");
        fs::create_dir_all(folder.join("figures/notes")).unwrap();
        fs::write(folder.join("figures/notes/todo.txt"), "keep").unwrap();
        fs::create_dir_all(folder.join("figures/My Folder")).unwrap();
        fs::write(folder.join("figures/My Folder/image.png"), "keep").unwrap();
        fs::write(folder.join("figures/readme.txt"), "keep").unwrap();
        crate::ops::remove_figure(&mut h, second).unwrap();
        file.save_checked(h.project()).unwrap();
        assert!(
            !folder.join("figures/second").exists(),
            "its own is deleted"
        );

        // The same through Overwrite, for a Figure added since.
        foreign_figure(&folder, "theirs-too");
        let third = add_image(&mut file, &mut h, tmp.path(), "third.png");
        file.save_overwriting(h.project()).unwrap();
        crate::ops::remove_figure(&mut h, third).unwrap();
        file.save_overwriting(h.project()).unwrap();
        assert!(!folder.join("figures/third").exists());

        for kept in [
            "figures/theirs/figure.json",
            "figures/theirs/image.png",
            "figures/theirs-too/figure.json",
            "figures/notes/todo.txt",
            "figures/My Folder/image.png",
            "figures/readme.txt",
            "figures/fig-3/figure.json",
        ] {
            assert!(folder.join(kept).exists(), "{kept}");
        }
        assert_eq!(&Project::open(&folder).unwrap(), h.project());
    }

    #[test]
    fn a_reopened_project_file_owns_the_figures_it_read_and_a_project_file_of_a_save_none_else() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.save_checked(h.project()).unwrap();

        // Reopened, it owns what project.json listed: removing one deletes its folder.
        let (mut reopened, project) = ProjectFile::open(&folder).unwrap();
        let mut h = History::new(project);
        foreign_figure(&folder, "theirs");
        // (the stamp covers project.json and the listed figure.json only, so this is no change)
        crate::ops::remove_figure(&mut h, 1).unwrap();
        reopened.save_checked(h.project()).unwrap();
        assert!(!folder.join("figures/second").exists());
        assert!(folder.join("figures/theirs/figure.json").exists());

        // The unchecked `Project::save` owns no folder, so it deletes none.
        foreign_figure(&folder, "other");
        h.project().save(&folder).unwrap();
        assert!(folder.join("figures/other/figure.json").exists());
    }

    #[test]
    fn a_figure_added_to_a_format_1_folder_never_takes_the_slug_of_its_old_figure() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        let mut h = History::new(project);
        assert_eq!(h.project().figures[0].slug, "fig-3");
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        crate::ops::remove_figure(&mut h, 0).unwrap();
        // `fig-3` is free in the model, but its image and Exports are still in the Project folder.
        let src = tmp.path().join("fig 3.png");
        write_png(&src, 20, 10);
        let new = add_image(&mut file, &mut h, tmp.path(), "fig 3.png");
        let slug = h.project().figures[new].slug.clone();
        assert_eq!(slug, "fig-3-2");
        let copy = folder.join("figures").join(&slug).join("image.png");
        let bytes = fs::read(&copy).unwrap();

        file.save_checked(h.project()).unwrap();
        // The new Figure's image is the new one, not the old Project folder's.
        assert_eq!(fs::read(&copy).unwrap(), bytes);
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&src).unwrap());
        assert_eq!(&Project::open(&folder).unwrap(), h.project());
        // The format-1 Figure is gone from the Project; its old image is left where it was.
        assert!(folder.join("image.png").is_file());
    }

    #[test]
    fn a_save_that_would_list_a_figure_without_its_image_is_refused_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, mut h, folder) = file_of(tmp.path());
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.save_checked(h.project()).unwrap();

        // Remove, save (its folder goes), undo: the Figure is back but its image is not.
        crate::ops::remove_figure(&mut h, 1).unwrap();
        file.save_checked(h.project()).unwrap();
        assert!(!folder.join("figures/second").exists());
        let saved = Project::open(&folder).unwrap();
        assert_eq!(saved.figures.len(), 1);
        assert!(h.undo());
        assert_eq!(h.project().figures.len(), 2);
        assert!(!file.has_images(h.project()));

        let before = snapshot(&folder);
        let err = file.save_checked(h.project()).unwrap_err();
        assert!(
            matches!(&err, IoError::FigureWithoutImage(slug) if slug == "second"),
            "{err}"
        );
        assert!(err.to_string().contains("second"), "{err}");
        assert!(matches!(
            file.save_overwriting(h.project()),
            Err(IoError::FigureWithoutImage(_))
        ));
        // Nothing was written, no folder was made, and the folder still opens as it was.
        assert_eq!(snapshot(&folder), before);
        assert_eq!(Project::open(&folder).unwrap(), saved);
        assert!(!file.changed_on_disk().unwrap());

        // Removing the Figure again is the way out: that save goes through.
        crate::ops::remove_figure(&mut h, 1).unwrap();
        file.save_checked(h.project()).unwrap();
        assert_eq!(&Project::open(&folder).unwrap(), h.project());
    }

    /// Copy the image of every Figure of `project` from the Project folder `from` to `to`.
    fn copy_images(project: &Project, from: &Path, to: &Path) {
        for figure in &project.figures {
            fs::create_dir_all(figure.folder(to)).unwrap();
            fs::copy(
                figure.image_path(&figure.folder(from)),
                figure.image_path(&figure.folder(to)),
            )
            .unwrap();
        }
    }

    #[test]
    fn a_figure_added_to_a_format_1_folder_is_saved_with_the_migration() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = format_1_folder(tmp.path(), "old");
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        let mut h = History::new(project);
        assert_eq!(file.format(), 1);
        let second = add_image(&mut file, &mut h, tmp.path(), "second.png");
        assert_eq!(second, 1);
        assert!(folder.join("figures/second/image.png").is_file());

        file.save_checked(h.project()).unwrap();
        // The format-1 Figure's files moved into its folder, the added Figure has its own.
        assert_eq!(
            fs::read(folder.join("project.v1.json")).unwrap(),
            FORMAT_1_TEXT.as_bytes()
        );
        assert!(folder.join("figures/fig-3/image.png").is_file());
        assert!(folder.join("figures/fig-3/fig-3.json").is_file());
        assert!(!folder.join("image.png").exists());
        assert!(folder.join("figures/second/figure.json").is_file());
        assert!(folder.join("figures/second/image.png").is_file());
        assert_eq!(&Project::open(&folder).unwrap(), h.project());
    }
    #[test]
    fn a_project_of_two_figures_saves_and_reopens_equal() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, folder) = two_figures(tmp.path());

        let (file, reopened) = ProjectFile::open(&folder).unwrap();
        assert_eq!(reopened, project);
        assert_eq!(reopened.shared.paper.as_deref(), Some("Doe2020"));
        // project.json lists the Figures in the Project's order; each has its own folder.
        let listed: serde_json::Value =
            serde_json::from_slice(&fs::read(folder.join("project.json")).unwrap()).unwrap();
        assert_eq!(
            listed["figures"],
            serde_json::json!([{"slug": "fig-3"}, {"slug": "a-second"}])
        );
        for figure in &reopened.figures {
            let figure_folder = file.figure_folder(figure);
            assert_eq!(figure_folder, folder.join("figures").join(&figure.slug));
            assert!(figure_folder.join("figure.json").is_file());
            figure.load_image(&figure_folder).unwrap();
        }
        // Saved again unchanged: the same bytes.
        let before = snapshot(&folder);
        let again = tmp.path().join("again.digiplot");
        fs::create_dir(&again).unwrap();
        copy_images(&reopened, &folder, &again);
        reopened.save(&again).unwrap();
        for file in [
            "project.json",
            "figures/fig-3/figure.json",
            "figures/a-second/figure.json",
        ] {
            assert_eq!(
                fs::read(again.join(file)).unwrap(),
                fs::read(folder.join(file)).unwrap(),
                "{file}"
            );
        }
        assert_eq!(snapshot(&folder), before);
    }

    #[test]
    fn a_change_to_any_figure_json_is_noticed_by_the_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, folder) = two_figures(tmp.path());
        let (mut file, mut mine) = ProjectFile::open(&folder).unwrap();
        assert!(!file.changed_on_disk().unwrap());

        // Another writer changes only the second Figure, keeping the length.
        let path = folder.join("figures/a-second/figure.json");
        let text = fs::read_to_string(&path).unwrap();
        let theirs = text.replace("\"H2O2\"", "\"HO2O\"");
        assert_eq!((theirs.len(), theirs != text), (text.len(), true));
        fs::write(&path, &theirs).unwrap();
        let project_json = fs::read(folder.join("project.json")).unwrap();
        assert!(file.changed_on_disk().unwrap());

        mine.figures[0].add_dataset("mine").unwrap();
        let err = file.save_checked(&mine).unwrap_err();
        assert!(matches!(err, IoError::ChangedOnDisk(_)), "{err}");
        // Nothing was written over theirs, nor anywhere else.
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
        assert_eq!(fs::read(folder.join("project.json")).unwrap(), project_json);
        assert_eq!(
            Project::open(&folder).unwrap().figures[0],
            project.figures[0]
        );

        // A Figure file deleted counts as changed too; reopening takes the new state.
        let (mut fresh, _) = ProjectFile::open(&folder).unwrap();
        fs::remove_file(folder.join("figures/fig-3/figure.json")).unwrap();
        assert!(fresh.changed_on_disk().unwrap());
        assert!(matches!(
            fresh.save_checked(&mine),
            Err(IoError::ChangedOnDisk(_))
        ));
        fresh.save_overwriting(&mine).unwrap();
        assert!(!fresh.changed_on_disk().unwrap());
        assert_eq!(Project::open(&folder).unwrap(), mine);
    }

    #[test]
    fn a_failed_save_is_retried_without_a_refusal_and_a_foreign_change_stays_noticed() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, folder) = two_figures(tmp.path());
        let (mut file, mut mine) = ProjectFile::open(&folder).unwrap();
        mine.figures[0].add_dataset("mine").unwrap();
        mine.figures[1].add_dataset("mine too").unwrap();

        // Stopped after the first figure.json: that write is ours, not another writer's.
        let mut calls = 0;
        let stop_second = &mut || {
            calls += 1;
            if calls == 2 {
                Err(io::Error::other("stopped"))
            } else {
                Ok(())
            }
        };
        assert!(file.save_checked_with(&mine, stop_second).is_err());
        assert!(!file.changed_on_disk().unwrap());
        file.save_checked(&mine).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), mine);

        // Another writer changes the folder; an overwrite that fails before writing anything
        // leaves the guard seeing their change.
        project.save(&folder).unwrap();
        assert!(file.changed_on_disk().unwrap());
        let err = file.save_overwriting_with(&mine, &mut || Err(io::Error::other("full")));
        assert!(err.is_err());
        assert!(file.changed_on_disk().unwrap());
        assert!(matches!(
            file.save_checked(&mine),
            Err(IoError::ChangedOnDisk(_))
        ));
    }

    #[test]
    fn a_project_without_figures_or_with_an_unusable_slug_is_not_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, folder) = sample(tmp.path());
        let before = snapshot(&folder);
        let refuse = |p: &Project| {
            let err = p.save(&folder).unwrap_err();
            assert_eq!(snapshot(&folder), before, "nothing written for {err}");
            err
        };

        let mut none = project.clone();
        none.figures.clear();
        let err = refuse(&none);
        assert!(matches!(err, IoError::FigureCount(0)), "{err}");
        assert!(err.to_string().contains("at least one figure"), "{err}");
        for bad in ["", "../evil", "Fig 3", "a/b", "-x", "x--y"] {
            let mut p = project.clone();
            p.figures.push(Figure::new(bad));
            assert!(
                matches!(refuse(&p), IoError::BadFigureSlug(s) if s == bad),
                "{bad:?}"
            );
        }
        let mut twice = project.clone();
        twice.figures.push(Figure::new("fig-3"));
        assert!(matches!(
            refuse(&twice),
            IoError::DuplicateFigureSlug(s) if s == "fig-3"
        ));
        // A checked save refuses the same way, and the guard still sees the folder unchanged.
        let (mut file, _) = ProjectFile::open(&folder).unwrap();
        assert!(matches!(
            file.save_checked(&none),
            Err(IoError::FigureCount(0))
        ));
        assert!(!file.changed_on_disk().unwrap());
    }

    #[test]
    fn a_format_2_folder_with_bad_figures_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, folder) = sample(tmp.path());
        let path = folder.join("project.json");
        let text = fs::read_to_string(&path).unwrap();
        let open_with = |figures: &str| {
            let list = "[\n    {\n      \"slug\": \"fig-3\"\n    }\n  ]";
            assert!(text.contains(list));
            fs::write(&path, text.replace(list, figures)).unwrap();
            Project::open(&folder).unwrap_err()
        };
        for slug in ["../fig-3", "", "Fig-3", "figures/fig-3"] {
            let err = open_with(&format!("[{{\"slug\": {slug:?}}}]"));
            assert!(
                matches!(&err, IoError::BadFigureSlug(s) if s == slug),
                "{err}"
            );
        }
        let err = open_with(r#"[{"slug": "fig-3"}, {"slug": "fig-3"}]"#);
        assert!(matches!(err, IoError::DuplicateFigureSlug(_)), "{err}");
        assert!(matches!(open_with("[]"), IoError::FigureCount(0)));
        assert!(matches!(open_with("7"), IoError::BadProjectFile(_)));
        let err = open_with(r#"[{"slug": "fig-3"}, {"slug": "other"}]"#);
        let missing = Path::new("figures/other/figure.json");
        assert!(
            matches!(&err, IoError::MissingFigureFile(p) if p.ends_with(missing)),
            "{err}"
        );
        fs::write(&path, &text).unwrap();
        Project::open(&folder).unwrap();
        fs::write(folder.join("figures/fig-3/figure.json"), "{ nope").unwrap();
        let err = Project::open(&folder).unwrap_err();
        assert!(matches!(err, IoError::BadFigureFile(..)), "{err}");
        assert!(err.to_string().contains("figure.json"), "{err}");
    }

    #[test]
    fn the_shared_metadata_is_saved_in_project_json() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut project, folder) = sample(tmp.path());
        project.shared.paper = Some("Doe2020".into());
        project.save(&folder).unwrap();
        let text = fs::read_to_string(folder.join("project.json")).unwrap();
        assert!(text.contains("\"paper\": \"Doe2020\""), "{text}");
        assert_eq!(Project::open(&folder).unwrap().shared, project.shared);
        // A format-1 file has none.
        let old = format_1_folder(tmp.path(), "old");
        assert_eq!(Project::open(&old).unwrap().shared, Default::default());
    }

    /// The text of a format-1 `project.json` holding `figure` under the Project `name`.
    fn format_1_text(name: &str, figure: &Figure) -> String {
        serde_json::to_string_pretty(&serde_json::json!({
            "format_version": 1,
            "name": name,
            "image_file": figure.image_file,
            "image_width": figure.image_width,
            "image_height": figure.image_height,
            "crop": figure.crop,
            "calibration": figure.calibration,
            "datasets": figure.datasets,
            "metadata": figure.metadata,
        }))
        .unwrap()
    }

    #[test]
    fn a_migrated_format_1_project_exports_the_same_bytes_under_the_same_name() {
        let tmp = tempfile::tempdir().unwrap();
        // A calibrated format-1 Project, exported as format 1 did: into the Project folder.
        let folder = tmp.path().join("Fig 3.digiplot");
        let mut figure = second_figure(tmp.path(), "unused", "OH");
        figure.image_file = "image.png".into();
        figure.metadata.figure = None;
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("project.json"), format_1_text("Fig 3", &figure)).unwrap();
        write_png(&folder.join("image.png"), 12, 9);
        let (mut file, project) = ProjectFile::open(&folder).unwrap();
        let v1 = &project.figures[0];
        assert_eq!(file.figure_folder(v1), folder);
        let v1_export = save_export(v1, &file.figure_folder(v1)).unwrap();
        assert_eq!(v1_export, folder.join("fig-3.json"));
        let v1_bytes = fs::read(&v1_export).unwrap();

        // The next save moves that Export into the Figure folder, untouched.
        file.save_checked(&project).unwrap();
        let moved = folder.join("figures/fig-3/fig-3.json");
        assert!(!v1_export.exists());
        assert_eq!(fs::read(&moved).unwrap(), v1_bytes);

        // Exporting the migrated Project writes the same bytes under the same name.
        let (file, migrated) = ProjectFile::open(&folder).unwrap();
        let v2 = &migrated.figures[0];
        assert_eq!(export_file_name(v2), "fig-3.json");
        let v2_export = save_export(v2, &file.figure_folder(v2)).unwrap();
        assert_eq!(v2_export, moved);
        assert_eq!(fs::read(&v2_export).unwrap(), v1_bytes);
        assert_eq!(
            crate::export_wpd(v2).unwrap().as_bytes(),
            v1_bytes.as_slice()
        );
    }

    /// A Project in `dir` with a second Figure and a Dataset, saved, and a copy of every file
    /// path (relative) with its bytes, to compare after a move.
    fn moved_project(dir: &Path) -> (ProjectFile, Project, BTreeMap<PathBuf, Vec<u8>>) {
        let (mut file, project, folder) = project_file(dir);
        let mut h = History::new(project);
        add_image(&mut file, &mut h, dir, "second.png");
        h.edit_figure(0, |p| p.add_dataset("OH").map(|_| ()))
            .unwrap();
        file.save_checked(h.project()).unwrap();
        (file, h.project().clone(), files_in(&folder))
    }

    /// Every file under `folder` (path relative to it) with its bytes.
    fn files_in(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(
                        path.strip_prefix(root).unwrap().to_path_buf(),
                        fs::read(&path).unwrap(),
                    );
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(folder, folder, &mut out);
        out
    }

    #[test]
    fn draft_a_move_on_the_same_volume_is_one_rename_and_the_file_follows_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, project, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        let to = tmp.path().join("deep").join("nested").join("kept.digiplot");
        let moved = file.move_to(&to).unwrap();
        assert!(matches!(moved, Moved::Renamed), "{moved:?}");
        assert!(!from.exists());
        assert_eq!(file.folder(), to);
        assert_eq!(files_in(&to), before);
        // The guard follows the folder: nothing changed on disk, and a checked save goes through
        // there, with the Figure folders found where they are now.
        assert!(!file.changed_on_disk().unwrap());
        file.save_checked(&project).unwrap();
        assert_eq!(Project::open(&to).unwrap(), project);
        assert!(file.has_images(&project));
    }

    #[test]
    fn draft_a_move_that_cannot_rename_copies_then_deletes_the_old_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        let to = tmp.path().join("other").join("copy.digiplot");
        let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
        let moved = move_folder_with(&from, &to, &no_rename, &copy_folder).unwrap();
        assert!(
            matches!(moved, Moved::Copied { left_behind: None }),
            "{moved:?}"
        );
        assert!(!from.exists(), "the old folder is deleted");
        assert_eq!(files_in(&to), before);
        ProjectFile::open(&to).unwrap();
    }

    #[test]
    fn draft_a_move_into_a_name_that_is_taken_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        // A folder with something in it, and an empty one: neither is merged into or replaced.
        let taken = tmp.path().join("taken.digiplot");
        fs::create_dir(&taken).unwrap();
        fs::write(taken.join("mine.txt"), "keep").unwrap();
        let empty = tmp.path().join("empty.digiplot");
        fs::create_dir(&empty).unwrap();
        for to in [&taken, &empty] {
            assert!(matches!(file.move_to(to), Err(IoError::FolderExists(_))));
            let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
            assert!(matches!(
                move_folder_with(&from, to, &no_rename, &copy_folder),
                Err(IoError::FolderExists(_))
            ));
            assert_eq!(file.folder(), from, "the Project stays where it was");
            assert_eq!(files_in(&from), before);
        }
        assert_eq!(fs::read(taken.join("mine.txt")).unwrap(), b"keep");
        assert!(fs::read_dir(&empty).unwrap().next().is_none());
    }

    #[test]
    fn draft_a_failed_move_leaves_the_folder_whole_and_nothing_at_the_target() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        // The place above the new folder is a file: no folder can be made there.
        let blocker = tmp.path().join("blocker");
        fs::write(&blocker, "a file").unwrap();
        let to = blocker.join("kept.digiplot");
        assert!(matches!(file.move_to(&to), Err(IoError::Io(_))));
        let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
        assert!(move_folder_with(&from, &to, &no_rename, &copy_folder).is_err());
        assert_eq!(file.folder(), from);
        assert_eq!(files_in(&from), before);
        ProjectFile::open(&from).unwrap();

        // A folder cannot be moved into itself.
        assert!(matches!(
            file.move_to(&from.join("inside.digiplot")),
            Err(IoError::Io(_))
        ));
        assert_eq!(files_in(&from), before);
    }

    /// A copy that fails half way removes what it copied and keeps the old folder whole. (A file
    /// held open without sharing cannot be read by the copy: Windows only.)
    #[cfg(windows)]
    #[test]
    fn draft_a_copy_that_fails_half_way_leaves_the_old_folder_whole_and_no_target() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(from.join("project.json"))
            .unwrap();
        let to = tmp.path().join("copy").join("kept.digiplot");
        let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
        assert!(move_folder_with(&from, &to, &no_rename, &copy_folder).is_err());
        assert!(!to.exists(), "what was copied is removed again");
        drop(held);
        assert_eq!(files_in(&from), before);
        ProjectFile::open(&from).unwrap();
    }

    #[test]
    fn draft_autosave_goes_through_the_guard_and_keeps_a_removed_figures_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, project, folder) = project_file(tmp.path());
        let mut h = History::new(project);
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.autosave(h.project()).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), *h.project());
        let second = folder.join("figures").join(&h.project().figures[1].slug);

        // Removing the Figure and autosaving: the project no longer lists it, its folder stays,
        // so undoing the removal gives a Project that opens.
        crate::ops::remove_figure(&mut h, 1).unwrap();
        file.autosave(h.project()).unwrap();
        assert_eq!(Project::open(&folder).unwrap().figures.len(), 1);
        assert!(second.is_dir(), "the folder of the removed Figure stays");
        assert!(h.undo());
        assert!(file.has_images(h.project()));
        file.autosave(h.project()).unwrap();
        assert_eq!(Project::open(&folder).unwrap().figures.len(), 2);

        // A real save deletes a folder the Project no longer lists, which the autosave kept.
        crate::ops::remove_figure(&mut h, 1).unwrap();
        file.autosave(h.project()).unwrap();
        assert!(second.is_dir());
        file.save_checked(h.project()).unwrap();
        assert!(!second.exists(), "a Save deletes it");

        // Another writer's change refuses the autosave, as it does a save.
        let (mut other, mut theirs) = ProjectFile::open(&folder).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        other.save_checked(&theirs).unwrap();
        let mut mine = h.project().clone();
        mine.figures[0].add_dataset("mine").unwrap();
        assert!(matches!(
            file.autosave(&mine),
            Err(IoError::ChangedOnDisk(_))
        ));
        assert_eq!(Project::open(&folder).unwrap(), theirs);
    }

    #[test]
    fn draft_a_copy_that_lost_something_is_refused_and_the_old_folder_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
        // A copy that reports success but drops a file, then one that cuts a file short.
        let drops_a_file = |from: &Path, to: &Path| {
            copy_folder(from, to)?;
            fs::remove_file(to.join("project.json"))
        };
        let cuts_a_file = |from: &Path, to: &Path| {
            copy_folder(from, to)?;
            let image = to.join("figures/fig/image.png");
            let bytes = fs::read(&image)?;
            fs::write(&image, &bytes[..bytes.len() - 1])
        };
        let adds_a_file = |from: &Path, to: &Path| {
            copy_folder(from, to)?;
            fs::write(to.join("extra.txt"), "x")
        };
        for (n, copy) in [
            &drops_a_file as &dyn Fn(&Path, &Path) -> io::Result<()>,
            &cuts_a_file,
            &adds_a_file,
        ]
        .into_iter()
        .enumerate()
        {
            let to = tmp.path().join(format!("moved-{n}")).join("kept.digiplot");
            let result = move_folder_with(&from, &to, &no_rename, copy);
            assert!(matches!(result, Err(IoError::Io(_))), "{n}: {result:?}");
            assert!(!to.exists(), "{n}: nothing is left at the target");
            assert_eq!(files_in(&from), before, "{n}: the old folder is whole");
        }
        // A faithful copy passes the check.
        let to = tmp.path().join("ok").join("kept.digiplot");
        assert!(matches!(
            move_folder_with(&from, &to, &no_rename, &copy_folder),
            Ok(Moved::Copied { left_behind: None })
        ));
        assert_eq!(files_in(&to), before);
    }

    #[test]
    fn draft_a_removed_figures_folder_kept_by_an_autosave_is_still_deleted_after_a_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut file, project, folder) = project_file(tmp.path());
        let mut h = History::new(project);
        add_image(&mut file, &mut h, tmp.path(), "second.png");
        file.autosave(h.project()).unwrap();
        let second = folder.join("figures").join(&h.project().figures[1].slug);
        crate::ops::remove_figure(&mut h, 1).unwrap();
        file.autosave(h.project()).unwrap();
        assert!(second.is_dir(), "the autosave kept it");

        // The Draft is opened again (a restart): the folder is still the Draft's to delete.
        // A folder with nothing of a Figure in it is not taken for one, and never touched.
        let stray = folder.join("figures").join("stray");
        fs::create_dir_all(&stray).unwrap();
        fs::write(stray.join("notes.txt"), "mine").unwrap();
        let (mut reopened, project) = ProjectFile::open(&folder).unwrap();
        assert_eq!(project.figures.len(), 1);
        // Only a Draft opts in (the caller knows it is one); a plain open does not own it.
        reopened.own_unlisted_figure_folders();
        reopened.save_checked(&project).unwrap();
        assert!(!second.exists(), "a Save deletes it");
        assert!(stray.join("notes.txt").is_file());
        // The first Figure's folder is untouched.
        assert!(reopened.has_images(&project));
    }

    #[test]
    fn draft_another_writers_unlisted_figure_folder_survives_a_plain_open_and_every_save() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, project, folder) = project_file(tmp.path());
        // Another writer has made a Figure folder with its image and has not listed it yet.
        let theirs = folder.join("figures").join("theirs");
        fs::create_dir_all(&theirs).unwrap();
        write_png(&theirs.join("image.png"), 5, 5);
        for overwriting in [false, true] {
            let (mut file, _) = ProjectFile::open(&folder).unwrap();
            if overwriting {
                file.save_overwriting(&project).unwrap();
            } else {
                file.save_checked(&project).unwrap();
            }
            assert!(
                theirs.join("image.png").is_file(),
                "overwriting: {overwriting}"
            );
        }
        // Even one that opted in is not asked to delete what it does not own: a folder made
        // after it opened, and one that holds nothing of a Figure.
        let (mut file, _) = ProjectFile::open(&folder).unwrap();
        file.own_unlisted_figure_folders();
        let later = folder.join("figures").join("later");
        fs::create_dir_all(&later).unwrap();
        write_png(&later.join("image.png"), 5, 5);
        let empty = folder.join("figures").join("empty");
        fs::create_dir_all(&empty).unwrap();
        file.save_checked(&project).unwrap();
        assert!(later.join("image.png").is_file());
        assert!(empty.is_dir());
        assert!(!theirs.exists(), "owned by the opt-in, so deleted");
    }

    #[test]
    fn draft_a_copy_of_a_folder_with_a_read_only_file_is_made_and_verified() {
        let tmp = tempfile::tempdir().unwrap();
        let (file, _, before) = moved_project(tmp.path());
        let from = file.folder().to_path_buf();
        let image = from.join("figures/fig/image.png");
        let mut permissions = fs::metadata(&image).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&image, permissions).unwrap();

        let no_rename = |_: &Path, _: &Path| Err(io::Error::other("another volume"));
        let to = tmp.path().join("copy").join("kept.digiplot");
        let result = move_folder_with(&from, &to, &no_rename, &copy_folder);

        // The attribute is not copied.
        let copied = to.join("figures/fig/image.png");
        let copy_is_read_only = fs::metadata(&copied).map(|m| m.permissions().readonly());
        // Restore the permissions first, so the temp folder can be cleaned up whatever happens.
        let restore = |path: &Path| {
            if let Ok(meta) = fs::metadata(path) {
                let mut permissions = meta.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                let _ = fs::set_permissions(path, permissions);
            }
        };
        restore(&image);
        restore(&copied);
        assert!(matches!(result, Ok(Moved::Copied { .. })), "{result:?}");
        assert!(!from.exists());
        assert_eq!(files_in(&to), before);
        assert!(!copy_is_read_only.unwrap(), "the new file is not read-only");
    }
}
