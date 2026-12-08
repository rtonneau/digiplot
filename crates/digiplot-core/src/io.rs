//! Project folder I/O: `<name>.digiplot/` holds `project.json` and a copy of the image (ADR 0002).

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::project::Project;

/// Version written to, and required in, `project.json`.
pub const FORMAT_VERSION: u32 = 1;

const PROJECT_FILE: &str = "project.json";
const FOLDER_SUFFIX: &str = "digiplot";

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

#[derive(Serialize)]
struct FileOut<'a> {
    format_version: u32,
    #[serde(flatten)]
    project: &'a Project,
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

impl Project {
    /// Create `<name>.digiplot/` inside `parent` (name = the image's file stem), copy the image
    /// into it as `image.png` / `image.jpg`, read its pixel size and write `project.json`.
    /// Returns the Project and its folder. Fails if the folder exists or the image is not PNG/JPEG.
    pub fn create(image_path: &Path, parent: &Path) -> Result<(Project, PathBuf), IoError> {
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
        let folder = parent.join(format!("{name}.{FOLDER_SUFFIX}"));
        if folder.exists() {
            return Err(IoError::FolderExists(folder));
        }
        fs::create_dir_all(&folder)?;

        let mut project = Project::new(name);
        project.image_file = image_file.to_string();
        project.image_width = width;
        project.image_height = height;

        let result = fs::copy(image_path, folder.join(image_file))
            .map_err(IoError::from)
            .and_then(|_| project.save(&folder));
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
        let out = FileOut {
            format_version: FORMAT_VERSION,
            project: self,
        };
        let json = serde_json::to_string_pretty(&out)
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
        let mut project: Project =
            serde_json::from_value(value).map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        if !matches!(project.image_file.as_str(), "image.png" | "image.jpg") {
            return Err(IoError::BadImageName(project.image_file));
        }
        let image = folder.join(&project.image_file);
        if !image.is_file() {
            return Err(IoError::MissingImage(image));
        }
        project.fill_missing_colours();
        Ok((project, stamp))
    }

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
            (p.image_file.as_str(), p.image_width, p.image_height),
            ("image.png", 40, 30)
        );
        assert!(p.image_path(&folder).is_file());
        assert_eq!(Project::open(&folder).unwrap(), p);

        p.calibration.set_point(X1, cp(1.0, 2.0, 0.5)).unwrap();
        let d = p.add_dataset("OH").unwrap();
        p.add_point(d, 10.5, 20.25).unwrap();
        p.set_crop(Some(CropRegion::new(1.0, 2.0, 3.0, 4.0).unwrap()))
            .unwrap();
        p.metadata.figure = Some("Fig. 35".into());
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
        let img = q.load_image(&moved).unwrap();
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
        assert_eq!(p.image_file, "image.jpg");
        assert_eq!((p.image_width, p.image_height), (8, 6));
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
        p.add_dataset("A").unwrap();
        p.add_dataset("B").unwrap();
        p.set_dataset_colour(1, [7, 8, 9]).unwrap();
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
        assert_eq!(opened.datasets[0].colour, Some(crate::PALETTE[0]));
        assert_eq!(opened.datasets[1].colour, Some(crate::PALETTE[1]));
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
        p.image_file = "../evil.png".into();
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
        p.add_dataset("OH").unwrap();
        file.save_checked(&p).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), p);
        // Our own write is not "another writer": a second checked save goes through.
        p.add_dataset("H2O2").unwrap();
        file.save_checked(&p).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), p);
        assert!(!file.changed_on_disk().unwrap());
    }

    #[test]
    fn opening_records_the_stamp_of_what_was_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, mut p, folder) = project_file(tmp.path());
        p.add_dataset("OH").unwrap();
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
        theirs.add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        assert!(file.changed_on_disk().unwrap());

        mine.add_dataset("mine").unwrap();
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
        theirs.add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();

        mine.add_dataset("mine").unwrap();
        file.save_overwriting(&mine).unwrap();
        assert_eq!(Project::open(&folder).unwrap(), mine);
        assert!(!file.changed_on_disk().unwrap());
        file.save_checked(&mine).unwrap();

        // The GUI's plain save never looks at the stamp (until ticket 6), but the guard then
        // sees that write as foreign.
        mine.add_dataset("more").unwrap();
        mine.save(&folder).unwrap();
        assert!(file.changed_on_disk().unwrap());
    }

    #[test]
    fn reopening_a_folder_gives_a_fresh_stamp() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut stale, _, folder) = project_file(tmp.path());
        let (mut fresh, mut p) = ProjectFile::open(&folder).unwrap();
        p.add_dataset("OH").unwrap();
        fresh.save_checked(&p).unwrap();
        assert!(stale.changed_on_disk().unwrap());
        assert!(stale.save_checked(&p).is_err());
        let (mut again, p2) = ProjectFile::open(&folder).unwrap();
        again.save_checked(&p2).unwrap();
    }
}
