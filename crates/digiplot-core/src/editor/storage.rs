//! Where an open Project lives, as a [`Session`](super::session::Session) sees it: a trait
//! ([`Storage`]) for what it needs (the image of a Figure, writing the Project, whether it can be
//! saved in place), and [`MemoryStorage`], the Project's files in a map, with no file system.
//! The desktop's Project folder implements the trait in `tabs.rs`; the web build uses
//! `MemoryStorage`.
//!
//! The trait is synchronous: the browser hands over the whole Project file up front.

use std::path::PathBuf;

use super::session::ImageStamp;
use crate::{Figure, IoError, Project, ProjectBytes, RgbaImage};

/// What a Session asks of where its Project lives.
pub trait Storage {
    /// The [`ImageStamp`] of the image copy of `figure` (`None` if it cannot say).
    fn image_stamp(&self, figure: &Figure) -> ImageStamp;

    /// The bytes of the image copy of `figure`, as stored (a PNG or JPEG).
    fn read_image(&self, figure: &Figure) -> Result<Vec<u8>, IoError>;

    /// Write the Project: `project.json` and the files of its Figures. The image copies of new
    /// Figures are put where the storage keeps them when the Figure is added (the host's call,
    /// as storages differ in how: a folder copies a file, memory takes bytes), so a write adds
    /// no image; it deletes what belongs to Figures the Project no longer lists.
    fn write_project(&mut self, project: &Project) -> Result<(), IoError>;

    /// True if the Project can be saved where it is (a folder whose files changed under the
    /// session cannot, until the user agrees to overwrite).
    fn can_save_in_place(&self) -> bool;

    /// True if every Figure of `project` still has its image copy: after a write that deleted the
    /// files of removed Figures, [`History::prune`](crate::History::prune) with this forgets the
    /// steps that would bring one back without its image.
    fn has_images(&self, project: &Project) -> bool {
        project
            .figures
            .iter()
            .all(|figure| self.read_image(figure).is_ok())
    }

    /// Read and decode the image copy of `figure`.
    fn load_image(&self, figure: &Figure) -> Result<RgbaImage, IoError> {
        let bytes = self.read_image(figure)?;
        Ok(figure.decode_image(&bytes)?.to_rgba8())
    }
}

/// A Project's files in memory: `project.json` and the other files by name (see
/// [`ProjectBytes`]), with no file system. Writing the Project replaces `project.json` and the
/// Figure files and drops the files of Figures it no longer lists.
#[derive(Debug, Clone, Default)]
pub struct MemoryStorage {
    bytes: ProjectBytes,
}

impl MemoryStorage {
    /// The storage of a Project given as its files (see [`Project::from_bytes`]).
    pub fn new(bytes: ProjectBytes) -> Self {
        Self { bytes }
    }

    /// The Project the files hold now.
    pub fn open(&self) -> Result<Project, IoError> {
        self.bytes.open()
    }

    /// The files as they are now (what a download would hold).
    pub fn bytes(&self) -> &ProjectBytes {
        &self.bytes
    }

    /// Keep `image` as the image copy of `figure` (for a Figure just added to the Project).
    pub fn add_image(&mut self, figure: &Figure, image: Vec<u8>) {
        self.bytes.files.insert(figure.image_key(), image);
    }

    /// True while the files are a format-1 Project, whose one image sits at the top of the
    /// folder (`image_file`) until a write migrates it into its Figure's folder.
    fn is_format_1(&self) -> bool {
        serde_json::from_slice::<serde_json::Value>(&self.bytes.project_json)
            .ok()
            .and_then(|v| v.get("format_version")?.as_u64())
            == Some(1)
    }

    /// The key the image copy of `figure` is under: its Figure's folder, or for a format-1
    /// Project the top-level `image_file` (as a folder is read).
    fn image_key_of(&self, figure: &Figure) -> String {
        let key = figure.image_key();
        if !self.bytes.files.contains_key(&key)
            && self.is_format_1()
            && self.bytes.files.contains_key(&figure.image_file)
        {
            figure.image_file.clone()
        } else {
            key
        }
    }

    /// Lose the image copy of `figure`.
    pub fn remove_image(&mut self, figure: &Figure) {
        self.bytes.files.remove(&figure.image_key());
    }
}

impl Storage for MemoryStorage {
    fn image_stamp(&self, figure: &Figure) -> ImageStamp {
        self.bytes
            .files
            .get(&self.image_key_of(figure))
            .map(|image| (image.len() as u64, None))
    }

    fn read_image(&self, figure: &Figure) -> Result<Vec<u8>, IoError> {
        let key = self.image_key_of(figure);
        self.bytes
            .files
            .get(&key)
            .cloned()
            .ok_or(IoError::MissingImage(PathBuf::from(key)))
    }

    fn write_project(&mut self, project: &Project) -> Result<(), IoError> {
        let written = project.to_bytes()?;
        // A format-1 Project is migrated by the write: its image moves into its Figure's folder.
        let moves: Vec<(String, String)> = project
            .figures
            .iter()
            .map(|figure| (self.image_key_of(figure), figure.image_key()))
            .filter(|(from, to)| from != to)
            .collect();
        for (from, to) in moves {
            if let Some(image) = self.bytes.files.remove(&from) {
                self.bytes.files.insert(to, image);
            }
        }
        let listed: Vec<String> = project
            .figures
            .iter()
            .map(|figure| figure.file_key(""))
            .collect();
        // The Figures' own folders only: what lies elsewhere is not a Figure's.
        self.bytes.files.retain(|name, _| {
            !name.starts_with("figures/") || listed.iter().any(|prefix| name.starts_with(prefix))
        });
        self.bytes.project_json = written.project_json;
        self.bytes.files.extend(written.files);
        Ok(())
    }

    fn can_save_in_place(&self) -> bool {
        true
    }
}
