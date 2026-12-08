//! Project folder I/O: `<name>.digiplot/` holds `project.json` and a copy of the image (ADR 0002).
//!
//! Format 1 holds one image, so it holds one Figure: a Project of one Figure is written as the
//! single `project.json` it always was (the Project's name with the Figure's fields), and a
//! `project.json` is read as a Project of one Figure whose slug comes from the name. A Project of
//! several Figures needs a later format and is refused on save.

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::calibration::Calibration;
use crate::metadata::Metadata;
use crate::project::{CropRegion, Dataset, Figure, Project};

/// Version written to, and required in, `project.json`.
pub const FORMAT_VERSION: u32 = 1;

const PROJECT_FILE: &str = "project.json";
const FOLDER_SUFFIX: &str = "digiplot";
/// How many Projects of one name get their own folder (`-2` ... `-99`) before the next one fails
/// with [`IoError::FolderExists`]: pastes within one second, images of the same name.
const MAX_PASTED_SUFFIX: u32 = 99;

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
    /// `project.json` was changed by someone else since this Project was opened or last saved
    /// (see [`ProjectFile`]); saving now would overwrite their work.
    ChangedOnDisk(PathBuf),
    /// The Project has no Figure, or several: format 1 holds exactly one.
    FigureCount(usize),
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
                "{PROJECT_FILE} has format version {v}; this digiplot reads version {FORMAT_VERSION}"
            ),
            Self::UnknownVersion(None) => {
                write!(f, "{PROJECT_FILE} has no format version")
            }
            Self::MissingImage(p) => write!(f, "the project image `{}` is missing", p.display()),
            Self::BadImageName(n) => write!(f, "{PROJECT_FILE} names an unsupported image `{n}`"),
            Self::ChangedOnDisk(folder) => write!(
                f,
                "{PROJECT_FILE} in `{}` changed on disk since it was opened (another digiplot \
                 window or program saved it): nothing was saved. Reopen the project to see \
                 those changes, or drive the open window (Live mode) instead of the folder",
                folder.display()
            ),
            Self::FigureCount(n) => write!(
                f,
                "{PROJECT_FILE} format {FORMAT_VERSION} holds exactly one figure, and this \
                 project has {n}"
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

/// `project.json` as format 1 writes it: the Project's name, then the fields of its one Figure.
/// The field order is the file's order.
#[derive(Serialize)]
struct FileOut<'a> {
    format_version: u32,
    name: &'a str,
    image_file: &'a str,
    image_width: u32,
    image_height: u32,
    crop: Option<CropRegion>,
    calibration: &'a Calibration,
    datasets: &'a [Dataset],
    metadata: &'a Metadata,
}

impl<'a> FileOut<'a> {
    /// The file of a Project of exactly one Figure; [`IoError::FigureCount`] otherwise.
    fn of(project: &'a Project) -> Result<Self, IoError> {
        let [figure] = project.figures.as_slice() else {
            return Err(IoError::FigureCount(project.figures.len()));
        };
        Ok(Self {
            format_version: FORMAT_VERSION,
            name: &project.name,
            image_file: &figure.image_file,
            image_width: figure.image_width,
            image_height: figure.image_height,
            crop: figure.crop,
            calibration: &figure.calibration,
            datasets: &figure.datasets,
            metadata: &figure.metadata,
        })
    }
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
    /// The Project of one Figure this file holds. The Figure's slug is that of the Project name,
    /// else of the image's stem, so its Export and Overlay keep the names they always had.
    fn into_project(self) -> Project {
        let figure = Figure {
            slug: Figure::slug_for(&self.name, &self.image_file),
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

/// Run `create` with `base`, then `base-2`, `base-3`... until one does not fail with
/// [`IoError::FolderExists`] (at most [`MAX_PASTED_SUFFIX`] names; then that error is returned).
/// Any other error stops at once.
fn first_free_name<T>(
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

/// What a path dropped on the window is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// A PNG or JPEG file (by extension): it becomes a Project.
    Image(PathBuf),
    /// A Project folder (`<name>.digiplot`, or any folder holding a `project.json`), also when it
    /// was its `project.json` that was dropped.
    Project(PathBuf),
    /// Anything else.
    Unsupported(PathBuf),
}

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

impl Project {
    /// Create `<name>.digiplot/` inside `parent` (name = the image's file stem), copy the image
    /// into it as `image.png` / `image.jpg`, read its pixel size and write `project.json`.
    /// Returns the Project and its folder. Fails if the folder exists or the image is not PNG/JPEG.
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

    /// The folder, the copy of the image (written by `write_image` to the path it is given) and
    /// `project.json` of a new Project; the folder is removed again if anything fails.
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
        let project = Project::from_figure(name, figure);

        let result = write_image(&folder.join(image_file)).and_then(|()| project.save(&folder));
        if let Err(e) = result {
            let _ = fs::remove_dir_all(&folder);
            return Err(e);
        }
        Ok((project, folder))
    }

    /// Write `project.json` into the folder atomically (temp file, then rename). This does not
    /// look at what is on disk: [`ProjectFile::save_checked`] does.
    pub fn save(&self, folder: &Path) -> Result<(), IoError> {
        self.save_stamped(folder).map(|_| ())
    }

    /// [`Project::save`], returning the stamp of the bytes written.
    fn save_stamped(&self, folder: &Path) -> Result<ProjectStamp, IoError> {
        let json = serde_json::to_string_pretty(&FileOut::of(self)?)
            .map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        let tmp = folder.join(format!("{PROJECT_FILE}.tmp"));
        fs::write(&tmp, &json)?;
        if let Err(e) = fs::rename(&tmp, folder.join(PROJECT_FILE)) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(ProjectStamp::of(json.as_bytes()))
    }

    /// Read a Project folder; a Dataset without a colour gets its palette colour. Fails on a missing or unknown-version `project.json`, or when the
    /// image copy is missing.
    pub fn open(folder: &Path) -> Result<Project, IoError> {
        Self::open_stamped(folder).map(|(project, _)| project)
    }

    /// [`Project::open`], also returning the stamp of the `project.json` bytes that were read.
    fn open_stamped(folder: &Path) -> Result<(Project, ProjectStamp), IoError> {
        let file = folder.join(PROJECT_FILE);
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(IoError::MissingProjectFile(folder.to_path_buf()));
            }
            Err(e) => return Err(e.into()),
        };
        let stamp = ProjectStamp::of(text.as_bytes());
        let mut value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        let version = value.get("format_version").and_then(|v| v.as_u64());
        if version != Some(u64::from(FORMAT_VERSION)) {
            return Err(IoError::UnknownVersion(version));
        }
        if let Some(obj) = value.as_object_mut() {
            obj.remove("format_version");
        }
        let file: FileIn =
            serde_json::from_value(value).map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        if !matches!(file.image_file.as_str(), "image.png" | "image.jpg") {
            return Err(IoError::BadImageName(file.image_file));
        }
        let image = folder.join(&file.image_file);
        if !image.is_file() {
            return Err(IoError::MissingImage(image));
        }
        let mut project = file.into_project();
        for figure in &mut project.figures {
            figure.fill_missing_colours();
        }
        Ok((project, stamp))
    }
}

impl Figure {
    /// Path of the image copy inside the Project's folder.
    pub fn image_path(&self, folder: &Path) -> PathBuf {
        folder.join(&self.image_file)
    }

    /// Decode the image copy in the Project's folder.
    pub fn load_image(&self, folder: &Path) -> Result<image::DynamicImage, IoError> {
        let path = self.image_path(folder);
        image::open(&path).map_err(|e| IoError::BadImage(path, e.to_string()))
    }
}

/// What `project.json` held when a Project was opened or last saved: its length and a hash of its
/// bytes. Only compared within one process, so the hash need not be stable across builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectStamp {
    len: u64,
    hash: u64,
}

impl ProjectStamp {
    fn of(bytes: &[u8]) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self {
            len: bytes.len() as u64,
            hash: hasher.finish(),
        }
    }

    /// The stamp of `project.json` as it is on disk now; `None` if the file is not there.
    pub fn read(folder: &Path) -> Result<Option<Self>, IoError> {
        match fs::read(folder.join(PROJECT_FILE)) {
            Ok(bytes) => Ok(Some(Self::of(&bytes))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

/// A Project folder with the stamp of its `project.json` as this process last read or wrote it:
/// the two-writer guard (ADR 0005). A checked save refuses with [`IoError::ChangedOnDisk`] when
/// another writer (a second digiplot, an agent working on the folder) changed the file since, so
/// nobody's work is silently overwritten. [`Project::save`] stays the unchecked write.
#[derive(Debug, Clone)]
pub struct ProjectFile {
    folder: PathBuf,
    stamp: ProjectStamp,
}

impl ProjectFile {
    /// Open a Project folder like [`Project::open`] and record the stamp of what was read.
    pub fn open(folder: &Path) -> Result<(Self, Project), IoError> {
        let (project, stamp) = Project::open_stamped(folder)?;
        let file = Self {
            folder: folder.to_path_buf(),
            stamp,
        };
        Ok((file, project))
    }

    /// Create a Project folder like [`Project::create`] and record the stamp of what was written.
    pub fn create(image_path: &Path, parent: &Path) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create(image_path, parent)?;
        let stamp = ProjectStamp::read(&folder)?
            .ok_or_else(|| IoError::MissingProjectFile(folder.clone()))?;
        Ok((Self { folder, stamp }, project))
    }

    /// Create a Project folder like [`Project::create_available`] and record the stamp of what was
    /// written.
    pub fn create_available(image_path: &Path, parent: &Path) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create_available(image_path, parent)?;
        let stamp = ProjectStamp::read(&folder)?
            .ok_or_else(|| IoError::MissingProjectFile(folder.clone()))?;
        Ok((Self { folder, stamp }, project))
    }

    /// Create a Project folder like [`Project::create_pasted`] and record the stamp of what was
    /// written.
    pub fn create_pasted(
        image: &RgbaImage,
        parent: &Path,
        unix_secs: u64,
    ) -> Result<(Self, Project), IoError> {
        let (project, folder) = Project::create_pasted(image, parent, unix_secs)?;
        let stamp = ProjectStamp::read(&folder)?
            .ok_or_else(|| IoError::MissingProjectFile(folder.clone()))?;
        Ok((Self { folder, stamp }, project))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The stamp recorded at the last open or save.
    pub fn stamp(&self) -> ProjectStamp {
        self.stamp
    }

    /// True if `project.json` is not what this process last read or wrote (changed, or gone).
    pub fn changed_on_disk(&self) -> Result<bool, IoError> {
        Ok(ProjectStamp::read(&self.folder)? != Some(self.stamp))
    }

    /// Save unless the file changed on disk since the last open or save, in which case nothing is
    /// written and the error is [`IoError::ChangedOnDisk`]. On success the stamp follows the
    /// write. (The check and the write are not one atomic step: two writers racing within the
    /// same instant can still collide; the guard catches the ordinary overlap.)
    pub fn save_checked(&mut self, project: &Project) -> Result<(), IoError> {
        if self.changed_on_disk()? {
            return Err(IoError::ChangedOnDisk(self.folder.clone()));
        }
        self.save_overwriting(project)
    }

    /// Save whatever is on disk (the user agreed to overwrite) and take the new stamp.
    pub fn save_overwriting(&mut self, project: &Project) -> Result<(), IoError> {
        self.stamp = project.save_stamped(&self.folder)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::{CalibrationPoint, CalibrationSlot::*};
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
        assert!(p.figures[0].image_path(&folder).is_file());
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
    }

    #[test]
    fn folder_can_be_renamed_and_image_loaded() {
        let tmp = tempfile::tempdir().unwrap();
        let (p, folder) = sample(tmp.path());
        let moved = tmp.path().join("renamed.digiplot");
        fs::rename(&folder, &moved).unwrap();
        let q = Project::open(&moved).unwrap();
        assert_eq!(q, p);
        let img = q.figures[0].load_image(&moved).unwrap();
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
        assert!(folder.join("image.jpg").is_file());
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
        fs::write(&disguised, b"GIF89a     ;").unwrap();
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
        let (_, folder) = sample(tmp.path());
        fs::remove_file(folder.join("image.png")).unwrap();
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
        let file = folder.join("project.json");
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
        assert!(text.contains("\"format_version\": 1"));
        fs::write(
            &file,
            text.replace("\"format_version\": 1", "\"format_version\": 99"),
        )
        .unwrap();
        assert!(matches!(
            Project::open(&folder),
            Err(IoError::UnknownVersion(Some(99)))
        ));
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
        let (mut p, folder) = sample(tmp.path());
        p.figures[0].image_file = "../evil.png".into();
        p.save(&folder).unwrap();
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
        let other = text.replace("\"fig\"", "\"fog\"");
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
        let png = image::open(folder.join("image.png")).unwrap().to_rgba8();
        assert_eq!(png, image);
        assert_eq!(
            image::ImageReader::open(folder.join("image.png"))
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
        assert!(folder.join("image.png").is_file());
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

    #[test]
    fn a_project_of_one_figure_is_still_written_as_format_1() {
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
        assert_eq!(text, FORMAT_1_TEXT);

        // Reading it gives the same Project back, and writing that again the same bytes.
        let reopened = Project::open(&folder).unwrap();
        assert_eq!(reopened, project);
        let again = tmp.path().join("again.digiplot");
        fs::create_dir(&again).unwrap();
        reopened.save(&again).unwrap();
        assert_eq!(
            fs::read_to_string(again.join("project.json")).unwrap(),
            text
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
            Project::open(&folder).unwrap()
        };

        let project = read("My Scan 2");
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
        assert_eq!(figure.image_path(&folder), folder.join("image.jpg"));

        // A name with no letter or digit: the slug is the image's stem.
        assert_eq!(read("图").figures[0].slug, "image");
    }

    #[test]
    fn a_new_project_names_its_figure_after_the_image() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("Fig. 7 (b).png");
        write_png(&src, 4, 4);
        let (project, _) = Project::create(&src, tmp.path()).unwrap();
        assert_eq!(project.name, "Fig. 7 (b)");
        assert_eq!(project.figures[0].slug, "fig-7-b");
        let (pasted, _) = Project::create_pasted(&pasted_image(), tmp.path(), 0).unwrap();
        assert_eq!(pasted.figures[0].slug, "pasted-19700101-000000");
        // Without a letter or digit in the name, the image file's stem.
        let (named, _) = Project::create_from_image(&pasted_image(), "图", tmp.path()).unwrap();
        assert_eq!(named.figures[0].slug, "image");
    }

    #[test]
    fn format_1_holds_exactly_one_figure() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut project, folder) = sample(tmp.path());
        let before = fs::read(folder.join("project.json")).unwrap();

        project.figures.push(Figure::new("second"));
        assert!(matches!(
            project.save(&folder),
            Err(IoError::FigureCount(2))
        ));
        project.figures.clear();
        let err = project.save(&folder).unwrap_err();
        assert!(matches!(err, IoError::FigureCount(0)), "{err}");
        assert!(err.to_string().contains("exactly one figure"), "{err}");
        // Nothing was written, not even a temp file; a checked save refuses the same way.
        assert_eq!(fs::read(folder.join("project.json")).unwrap(), before);
        assert!(!folder.join("project.json.tmp").exists());
        let (mut file, _) = ProjectFile::open(&folder).unwrap();
        assert!(matches!(
            file.save_checked(&project),
            Err(IoError::FigureCount(0))
        ));
        assert!(!file.changed_on_disk().unwrap());
    }

    #[test]
    fn the_shared_metadata_is_not_part_of_format_1() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut project, folder) = sample(tmp.path());
        project.shared.paper = Some("Doe2020".into());
        project.save(&folder).unwrap();
        let text = fs::read_to_string(folder.join("project.json")).unwrap();
        assert!(
            !text.contains("Doe2020") && !text.contains("shared"),
            "{text}"
        );
        assert_eq!(Project::open(&folder).unwrap().shared, Default::default());
    }
}
