//! Project folder I/O: `<name>.digiplot/` holds `project.json` and a copy of the image (ADR 0002).

use std::ffi::OsStr;
use std::fmt;
use std::fs;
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

    /// Write `project.json` into the folder atomically (temp file, then rename).
    pub fn save(&self, folder: &Path) -> Result<(), IoError> {
        let out = FileOut {
            format_version: FORMAT_VERSION,
            project: self,
        };
        let json = serde_json::to_string_pretty(&out)
            .map_err(|e| IoError::BadProjectFile(e.to_string()))?;
        let tmp = folder.join(format!("{PROJECT_FILE}.tmp"));
        fs::write(&tmp, json)?;
        if let Err(e) = fs::rename(&tmp, folder.join(PROJECT_FILE)) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    /// Read a Project folder; a Dataset without a colour gets its palette colour. Fails on a missing or unknown-version `project.json`, or when the
    /// image copy is missing.
    pub fn open(folder: &Path) -> Result<Project, IoError> {
        let file = folder.join(PROJECT_FILE);
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(IoError::MissingProjectFile(folder.to_path_buf()));
            }
            Err(e) => return Err(e.into()),
        };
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
        Ok(project)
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
}
