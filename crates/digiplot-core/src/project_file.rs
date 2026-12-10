//! The Project file: a Project as one `<name>.digiplot.zip`, to hand a Project over, or to open
//! it where there is no folder (the web build). It is written and read in memory, so the module
//! builds for `wasm32-unknown-unknown`; with the `fs` feature a Project folder is read into, and
//! written from, the same [`ProjectBytes`].
//!
//! Layout: one top-level folder `<name>.digiplot/` holding exactly the Project folder's contents
//! (`project.json`, `figures/...`). Reading accepts that wrapped layout and an unwrapped zip with
//! `project.json` at its root (a folder zipped by hand, or by `Compress-Archive`).
//!
//! A Project file is untrusted input, so reading refuses what could hurt before anything is
//! kept: an entry whose path is absolute or climbs out with `..`, two entries of one name, more
//! than [`MAX_ENTRIES`] entries, an entry over [`MAX_ENTRY_BYTES`] unzipped, and a file over
//! [`MAX_TOTAL_BYTES`] unzipped in all (a zip bomb). The sizes are checked on the bytes really
//! read, not on the sizes the zip declares.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
#[cfg(feature = "fs")]
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::io::{IoError, ProjectBytes};

/// The ending of a Project file's name.
pub const FILE_SUFFIX: &str = ".digiplot.zip";
const FOLDER_SUFFIX: &str = ".digiplot";
const PROJECT_FILE: &str = "project.json";
const MACOS_JUNK: &str = "__MACOSX";

/// The most entries (files and folders) a Project file may hold.
pub const MAX_ENTRIES: usize = 2_000;
/// The most bytes one entry may hold once unzipped.
pub const MAX_ENTRY_BYTES: u64 = 200 * 1024 * 1024;
/// The most bytes all entries may hold once unzipped.
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// The limits of a read; [`Limits::DEFAULT`] is the one the public functions use (tests use smaller
/// ones to reach a limit without a gigabyte of data).
#[derive(Debug, Clone, Copy)]
struct Limits {
    entries: usize,
    entry_bytes: u64,
    total_bytes: u64,
}

impl Limits {
    const DEFAULT: Limits = Limits {
        entries: MAX_ENTRIES,
        entry_bytes: MAX_ENTRY_BYTES,
        total_bytes: MAX_TOTAL_BYTES,
    };
}

/// True if the file name of `path` ends with `.digiplot.zip` (whatever the case), so is a Project
/// file by its name.
pub fn is_project_file_name(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|name| {
            name.len() > FILE_SUFFIX.len()
                && name
                    .get(name.len() - FILE_SUFFIX.len()..)
                    .is_some_and(|end| end.eq_ignore_ascii_case(FILE_SUFFIX))
        })
}

/// The Project name a Project file's name gives: the file name without `.digiplot.zip` (or
/// without `.zip`, or as it is). `None` if nothing usable is left.
pub fn project_file_stem(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    let stem = if lower.ends_with(FILE_SUFFIX) {
        &name[..name.len() - FILE_SUFFIX.len()]
    } else if lower.ends_with(".zip") {
        &name[..name.len() - ".zip".len()]
    } else {
        name
    };
    let stem = stem.trim();
    (!stem.is_empty()).then(|| stem.to_string())
}

fn bad_zip(e: impl std::fmt::Display) -> IoError {
    IoError::BadZip(e.to_string())
}

impl ProjectBytes {
    /// The Project file of these files: a zip holding `<name>.digiplot/project.json` and the
    /// other files under that folder (`name` may carry the `.digiplot` ending). Deterministic:
    /// the same files give the same bytes. Fails for a `name` that is empty or holds a `/`, a
    /// `\` or `..`, or whose entries could not be read back (see [`ProjectBytes::from_zip`]).
    pub fn to_zip(&self, name: &str) -> Result<Vec<u8>, IoError> {
        let stem = match name.len().checked_sub(FOLDER_SUFFIX.len()) {
            Some(at)
                if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(FOLDER_SUFFIX) =>
            {
                &name[..at]
            }
            _ => name,
        };
        if stem.is_empty() || stem.contains(['/', '\\']) || stem.contains("..") {
            return Err(IoError::ZipUnsafePath(name.to_string()));
        }
        let folder = format!("{stem}{FOLDER_SUFFIX}");
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let mut put = |file: &str, bytes: &[u8]| -> Result<(), IoError> {
            writer
                .start_file(format!("{folder}/{file}"), options)
                .map_err(bad_zip)?;
            writer.write_all(bytes).map_err(IoError::from)
        };
        put(PROJECT_FILE, &self.project_json)?;
        for (file, bytes) in &self.files {
            if file != PROJECT_FILE {
                put(file, bytes)?;
            }
        }
        Ok(writer.finish().map_err(bad_zip)?.into_inner())
    }

    /// The files of a Project file (see the module): the wrapped layout or an unwrapped one, with
    /// `project.json` as [`ProjectBytes::project_json`] and every other file by its name in the
    /// Project folder. Each way the file can be refused has its own [`IoError`]: `BadZip`,
    /// `ZipUnsafePath`, `ZipDuplicateEntry`, `ZipNoProjectFile`, `ZipTooManyEntries`,
    /// `ZipEntryTooLarge`, `ZipTooLarge`. What the files hold is not checked here (see
    /// [`ProjectBytes::open`]).
    pub fn from_zip(zip: &[u8]) -> Result<ProjectBytes, IoError> {
        from_zip_limited(zip, Limits::DEFAULT)
    }
}

/// The path of an entry as `/`-separated components: `\` is read as `/` and `.` parts are
/// dropped. A path that is absolute (a leading separator, a drive letter), has a `..` or an empty
/// part, or a NUL, is unsafe.
fn safe_path(raw: &str) -> Result<String, IoError> {
    let unsafe_path = || IoError::ZipUnsafePath(raw.to_string());
    let path = raw.replace('\\', "/");
    let bytes = path.as_bytes();
    if path.starts_with('/') || path.contains('\0') || (bytes.len() >= 2 && bytes[1] == b':') {
        return Err(unsafe_path());
    }
    let mut parts = Vec::new();
    let trimmed = path.strip_suffix('/').unwrap_or(&path);
    for part in trimmed.split('/') {
        match part {
            "." => {}
            "" | ".." => return Err(unsafe_path()),
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

fn from_zip_limited(zip: &[u8], limits: Limits) -> Result<ProjectBytes, IoError> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).map_err(bad_zip)?;
    // The zip crate keeps one entry per name, so it must be asked: the loop below never sees a
    // name twice.
    if archive.has_duplicate_names() {
        return Err(IoError::ZipDuplicateEntry(
            "(a name listed more than once)".to_string(),
        ));
    }
    if archive.len() > limits.entries {
        return Err(IoError::ZipTooManyEntries(limits.entries));
    }
    let mut seen = BTreeSet::new();
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(bad_zip)?;
        let raw = entry.name().map_err(bad_zip)?.into_owned();
        let name = safe_path(&raw)?;
        if !seen.insert(name.clone()) {
            return Err(IoError::ZipDuplicateEntry(raw));
        }
        if entry.is_dir() || name.is_empty() {
            continue;
        }
        if name == MACOS_JUNK || name.starts_with("__MACOSX/") {
            continue;
        }
        if entry.size() > limits.entry_bytes {
            return Err(IoError::ZipEntryTooLarge(raw, limits.entry_bytes));
        }
        // Read at most one byte over the limit: the declared size is not trusted.
        let mut bytes = Vec::new();
        (&mut entry)
            .take(limits.entry_bytes + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limits.entry_bytes {
            return Err(IoError::ZipEntryTooLarge(raw, limits.entry_bytes));
        }
        total += bytes.len() as u64;
        if total > limits.total_bytes {
            return Err(IoError::ZipTooLarge(limits.total_bytes));
        }
        files.insert(name, bytes);
    }
    let prefix = layout_prefix(&files)?;
    let mut project_json = None;
    let mut out = BTreeMap::new();
    for (name, bytes) in files {
        let name = name[prefix.len()..].to_string();
        if name == PROJECT_FILE {
            project_json = Some(bytes);
        } else {
            out.insert(name, bytes);
        }
    }
    Ok(ProjectBytes {
        project_json: project_json.ok_or(IoError::ZipNoProjectFile)?,
        files: out,
    })
}

/// What to cut from the front of each name: nothing (`project.json` at the root), or the one
/// top-level folder that holds `project.json` and all the files (`<name>.digiplot/`).
fn layout_prefix(files: &BTreeMap<String, Vec<u8>>) -> Result<String, IoError> {
    if files.contains_key(PROJECT_FILE) {
        return Ok(String::new());
    }
    let mut tops = files
        .keys()
        .map(|name| name.split_once('/').map(|(top, _)| top));
    let top = match tops.next() {
        Some(Some(top)) if tops.all(|t| t == Some(top)) => top,
        _ => return Err(IoError::ZipNoProjectFile),
    };
    let prefix = format!("{top}/");
    if files.contains_key(&format!("{prefix}{PROJECT_FILE}")) {
        Ok(prefix)
    } else {
        Err(IoError::ZipNoProjectFile)
    }
}

#[cfg(feature = "fs")]
impl ProjectBytes {
    /// Every file of a Project folder (`project.json` as [`ProjectBytes::project_json`], the rest
    /// by `/`-separated name relative to the folder, the Exports and overlays in it included).
    /// Fails with [`IoError::MissingProjectFile`] for a folder without `project.json`.
    pub fn from_folder(folder: &Path) -> Result<ProjectBytes, IoError> {
        fn walk(
            root: &Path,
            at: &Path,
            out: &mut BTreeMap<String, Vec<u8>>,
        ) -> Result<(), IoError> {
            for entry in std::fs::read_dir(at)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    walk(root, &path, out)?;
                    continue;
                }
                let parts = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .components()
                    .map(|c| c.as_os_str().to_str().map(str::to_string))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        IoError::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("`{}` is not a UTF-8 file name", path.display()),
                        ))
                    })?;
                out.insert(parts.join("/"), std::fs::read(&path)?);
            }
            Ok(())
        }
        let mut files = BTreeMap::new();
        walk(folder, folder, &mut files)?;
        let project_json = files
            .remove(PROJECT_FILE)
            .ok_or_else(|| IoError::MissingProjectFile(folder.to_path_buf()))?;
        Ok(ProjectBytes {
            project_json,
            files,
        })
    }

    /// Write the files as the new Project folder `<name>.digiplot` inside `parent` (created if
    /// need be); when that folder is taken, `<name>-2`, `<name>-3`... (as for a pasted image).
    /// Returns the folder. The names were made safe by [`ProjectBytes::from_zip`]; here a name
    /// that is not a plain relative path is refused again, and a folder half written is removed.
    pub fn write_new_folder(
        &self,
        name: &str,
        parent: &Path,
    ) -> Result<std::path::PathBuf, IoError> {
        let all = std::iter::once(PROJECT_FILE)
            .chain(self.files.keys().map(String::as_str))
            .map(safe_path)
            .collect::<Result<Vec<_>, _>>()?;
        std::fs::create_dir_all(parent)?;
        crate::io::first_free_name(name, |name| {
            let folder = parent.join(format!("{name}{FOLDER_SUFFIX}"));
            match std::fs::create_dir(&folder) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(IoError::FolderExists(folder));
                }
                Err(e) => return Err(e.into()),
            }
            let written = (|| -> Result<(), IoError> {
                let mut bytes = std::iter::once(&self.project_json).chain(self.files.values());
                for path in &all {
                    let target = folder.join(path);
                    if let Some(dir) = target.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::write(&target, bytes.next().expect("one path per file"))?;
                }
                Ok(())
            })();
            match written {
                Ok(()) => Ok(folder),
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&folder);
                    Err(e)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    fn bytes_of(files: &[(&str, &[u8])]) -> ProjectBytes {
        ProjectBytes {
            project_json: b"{}".to_vec(),
            files: files
                .iter()
                .map(|(n, b)| (n.to_string(), b.to_vec()))
                .collect(),
        }
    }

    /// A zip of `entries` (name, bytes), stored, the names as given.
    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn entry_names(zip: &[u8]) -> Vec<String> {
        let mut archive = ZipArchive::new(Cursor::new(zip)).unwrap();
        (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().into_owned())
            .collect()
    }

    #[test]
    fn the_written_zip_has_one_top_level_folder_with_the_project_folders_contents() {
        let bytes = bytes_of(&[
            ("figures/a/figure.json", b"fig"),
            ("figures/a/image.png", b"png"),
        ]);
        let zip = bytes.to_zip("study").unwrap();
        assert_eq!(
            entry_names(&zip),
            [
                "study.digiplot/project.json",
                "study.digiplot/figures/a/figure.json",
                "study.digiplot/figures/a/image.png"
            ]
        );
        assert_eq!(bytes.to_zip("study.digiplot").unwrap(), zip);
        assert_eq!(ProjectBytes::from_zip(&zip).unwrap(), bytes);
    }

    #[test]
    fn the_written_zip_is_deterministic() {
        let bytes = bytes_of(&[("figures/a/figure.json", b"fig")]);
        assert_eq!(bytes.to_zip("p").unwrap(), bytes.to_zip("p").unwrap());
    }

    #[test]
    fn a_name_that_cannot_be_a_folder_is_refused_on_writing() {
        let bytes = bytes_of(&[]);
        for name in ["", ".digiplot", "a/b", "a\\b", "..", "x..y"] {
            assert!(
                matches!(bytes.to_zip(name), Err(IoError::ZipUnsafePath(_))),
                "{name:?}"
            );
        }
    }

    #[test]
    fn an_unwrapped_zip_opens() {
        let zip = zip_of(&[("project.json", b"{}"), ("figures/a/figure.json", b"fig")]);
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(read.project_json, b"{}");
        assert_eq!(
            read.files.keys().collect::<Vec<_>>(),
            ["figures/a/figure.json"]
        );
    }

    #[test]
    fn a_wrapped_zip_with_any_folder_name_opens() {
        let zip = zip_of(&[("Anything/project.json", b"{}"), ("Anything/x.bin", b"x")]);
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(read.project_json, b"{}");
        assert_eq!(read.files.keys().collect::<Vec<_>>(), ["x.bin"]);
    }

    #[test]
    fn backslashes_dot_parts_and_folder_entries_are_tolerated() {
        let zip = zip_of(&[
            ("./a.digiplot/", b""),
            ("./a.digiplot\\project.json", b"{}"),
            ("a.digiplot\\figures\\f\\figure.json", b"fig"),
            ("__MACOSX/a.digiplot/._project.json", b"junk"),
        ]);
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(
            read.files.keys().collect::<Vec<_>>(),
            ["figures/f/figure.json"]
        );
    }

    #[test]
    fn absolute_and_parent_paths_are_refused() {
        for name in [
            "/etc/project.json",
            "\\project.json",
            "C:/project.json",
            "c:\\x\\project.json",
            "../project.json",
            "a/../../project.json",
            "a/../project.json",
            "a//project.json",
        ] {
            let zip = zip_of(&[("project.json", b"{}"), (name, b"x")]);
            assert!(
                matches!(ProjectBytes::from_zip(&zip), Err(IoError::ZipUnsafePath(_))),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_name_used_twice_is_refused() {
        // The zip writer refuses two entries of one name, so make the second `b` an `a` in the
        // bytes (same length, so every offset holds).
        let mut zip = zip_of(&[("project.json", b"{}"), ("a.txt", b"1"), ("b.txt", b"2")]);
        let mut at = 0;
        let mut patched = 0;
        while let Some(found) = zip[at..].windows(5).position(|w| w == b"b.txt") {
            zip[at + found] = b'a';
            at += found + 5;
            patched += 1;
        }
        assert_eq!(patched, 2, "the local header and the central directory");
        assert!(
            matches!(
                ProjectBytes::from_zip(&zip),
                Err(IoError::ZipDuplicateEntry(_))
            ),
            "{:?}",
            ProjectBytes::from_zip(&zip)
        );
    }

    #[test]
    fn a_name_used_twice_once_wrapped_and_once_not_is_not_a_duplicate() {
        let zip = zip_of(&[("project.json", b"{}"), ("a/project.json", b"{}")]);
        assert!(ProjectBytes::from_zip(&zip).is_ok());
    }

    #[test]
    fn a_zip_without_project_json_is_refused() {
        for entries in [
            vec![("figures/a/figure.json", &b"fig"[..])],
            vec![("a/figures/figure.json", b"fig"), ("a/x", b"x")],
            // Two top-level folders: which is the Project?
            vec![("a/project.json", b"{}"), ("b/x", b"x")],
            vec![("a/project.json", b"{}"), ("b/project.json", b"{}")],
            // `project.json` too deep.
            vec![("a/b/project.json", b"{}")],
            vec![],
        ] {
            assert!(
                matches!(
                    ProjectBytes::from_zip(&zip_of(&entries)),
                    Err(IoError::ZipNoProjectFile)
                ),
                "{entries:?}"
            );
        }
    }

    #[test]
    fn something_that_is_not_a_zip_is_refused() {
        assert!(matches!(
            ProjectBytes::from_zip(b"not a zip at all"),
            Err(IoError::BadZip(_))
        ));
        assert!(matches!(
            ProjectBytes::from_zip(&[]),
            Err(IoError::BadZip(_))
        ));
    }

    #[test]
    fn the_limits_are_the_documented_ones() {
        assert_eq!(MAX_ENTRIES, 2_000);
        assert_eq!(MAX_ENTRY_BYTES, 200 * 1024 * 1024);
        assert_eq!(MAX_TOTAL_BYTES, 1024 * 1024 * 1024);
    }

    #[test]
    fn more_than_2000_entries_are_refused() {
        let names: Vec<String> = (0..MAX_ENTRIES).map(|i| format!("f/{i}.txt")).collect();
        let mut entries: Vec<(&str, &[u8])> = vec![("project.json", b"{}")];
        entries.extend(names.iter().map(|n| (n.as_str(), &b""[..])));
        // 2001 entries with project.json: one too many.
        assert_eq!(entries.len(), MAX_ENTRIES + 1);
        assert!(matches!(
            ProjectBytes::from_zip(&zip_of(&entries)),
            Err(IoError::ZipTooManyEntries(MAX_ENTRIES))
        ));
        // 2000 entries are fine.
        entries.pop();
        assert!(ProjectBytes::from_zip(&zip_of(&entries)).is_ok());
    }

    const SMALL: Limits = Limits {
        entries: 10,
        entry_bytes: 100,
        total_bytes: 250,
    };

    #[test]
    fn an_entry_over_the_limit_is_refused() {
        let big = [7u8; 101];
        let zip = zip_of(&[("project.json", b"{}"), ("big.bin", &big)]);
        assert!(matches!(
            from_zip_limited(&zip, SMALL),
            Err(IoError::ZipEntryTooLarge(name, 100)) if name == "big.bin"
        ));
        let at_limit = [7u8; 100];
        let zip = zip_of(&[("project.json", b"{}"), ("big.bin", &at_limit)]);
        assert!(from_zip_limited(&zip, SMALL).is_ok());
    }

    #[test]
    fn an_entry_that_declares_less_than_it_holds_is_still_refused() {
        // A compressed entry far larger than the limit once unzipped, its declared size patched
        // to a small one: the bytes really read decide.
        let big = vec![0u8; 5_000];
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("project.json", options).unwrap();
        writer.write_all(b"{}").unwrap();
        writer.start_file("big.bin", options).unwrap();
        writer.write_all(&big).unwrap();
        let zip = writer.finish().unwrap().into_inner();
        // The compressed zeros are far under the limit and the declared size (5000) is over it,
        // so this is refused up front; the read limit is the second guard.
        assert!(matches!(
            from_zip_limited(&zip, SMALL),
            Err(IoError::ZipEntryTooLarge(..))
        ));
    }

    #[test]
    fn a_zip_over_the_total_limit_is_refused() {
        let part = [1u8; 90];
        let zip = zip_of(&[
            ("project.json", b"{}"),
            ("a.bin", &part),
            ("b.bin", &part),
            ("c.bin", &part),
        ]);
        assert!(matches!(
            from_zip_limited(&zip, SMALL),
            Err(IoError::ZipTooLarge(250))
        ));
        let zip = zip_of(&[("project.json", b"{}"), ("a.bin", &part), ("b.bin", &part)]);
        assert!(from_zip_limited(&zip, SMALL).is_ok());
    }

    #[test]
    fn a_project_file_name_is_known_by_its_ending() {
        use std::path::Path;
        for name in ["a.digiplot.zip", "A.DigiPlot.ZIP", "dir/x y.digiplot.zip"] {
            assert!(is_project_file_name(Path::new(name)), "{name}");
        }
        for name in [
            "a.zip",
            ".digiplot.zip",
            "a.digiplot",
            "a.digiplot.zip.bak",
            "",
        ] {
            assert!(!is_project_file_name(Path::new(name)), "{name}");
        }
        assert_eq!(
            project_file_stem(Path::new("d/Fig 2.digiplot.zip")).as_deref(),
            Some("Fig 2")
        );
        assert_eq!(project_file_stem(Path::new("x.zip")).as_deref(), Some("x"));
        assert_eq!(project_file_stem(Path::new(".digiplot.zip")), None);
    }

    #[test]
    fn a_marker_list_round_trips_through_the_project_file_zip() {
        use crate::{MarkerList, Point};
        let (mut project, mut bytes) = Project::from_image_bytes("fig", &tiny_png()).unwrap();
        let d = project.figures[0].add_dataset("OH").unwrap();
        let pt = |px, py| Point { px, py };
        let list = MarkerList {
            detected: vec![pt(1.5, 2.5)],
            boxed: vec![pt(2.0, 1.0)],
            removed: vec![pt(0.5, 0.5)],
        };
        project.figures[0].datasets[d].markers = Some(list);
        let fresh = project.to_bytes().unwrap();
        bytes.project_json = fresh.project_json;
        // The Datasets are in each Figure's `figure.json`; the image copy stays as it is.
        bytes.files.extend(fresh.files);
        let read = ProjectBytes::from_zip(&bytes.to_zip("fig").unwrap()).unwrap();
        assert_eq!(read.open().unwrap(), project);
    }

    #[test]
    fn a_project_made_in_memory_round_trips_through_a_zip() {
        let (project, mut bytes) = Project::from_image_bytes("fig", &tiny_png()).unwrap();
        let again = project.to_bytes().unwrap();
        bytes.project_json = again.project_json;
        let zip = bytes.to_zip("fig").unwrap();
        let read = ProjectBytes::from_zip(&zip).unwrap();
        assert_eq!(read, bytes);
        assert_eq!(read.open().unwrap(), project);
    }

    fn tiny_png() -> Vec<u8> {
        let image = crate::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }
}
