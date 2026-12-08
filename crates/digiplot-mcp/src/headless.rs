//! Headless mode: the tools work on Project folders, with no window (ADR 0005).
//!
//! [`Headless`] keeps every Project it opened with a [`History`] (undo and redo last as long as
//! the server) and the decoded images of the Figures used so far, and one of them is current.
//! Every change is saved to the Project files at once through the two-writer guard
//! ([`ProjectFile::save_checked`]), so a format-1 folder is migrated to format 2 at its first
//! change; when the files changed on disk (the Project is probably open in the digiplot window),
//! the change is refused and rolled back, and the message names Live mode as the way to work on
//! it. After a save the History forgets the steps that would bring back a Figure whose folder the
//! save deleted ([`History::prune`]).
//!
//! A Project holds one or more Figures. A call names its Figure with `figure`; without it the
//! only Figure is meant, and a Project of several fails with an error that lists them (there is no
//! window here whose Figure could be the default).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use digiplot_core::control::{FigureAdded, add_figure_from_file, unknown_project};
use digiplot_core::{
    CropRegion, CsvLayout, DetectedAxes, Figure, FigureInfo, FigureRef, History, IoError,
    OpOutcome, Operation, ProjectFile, RgbaImage, apply_with_image, detect_axes, image_colours,
    resolve_figure,
};

use crate::tools::{
    ExecResult, Executor, Exported, ExportedAll, ExportedCsv, Mode, ProjectInfo, Saved, Step,
    TabInfo, View, ViewRequest,
};

/// One open Project.
struct Session {
    file: ProjectFile,
    history: History,
    /// The decoded image of each Figure used so far, by slug. Read from the Figure's folder at its
    /// first use; dropped when the Project no longer has the Figure (an add undone), so a Figure
    /// that later takes the slug reads its own image.
    images: BTreeMap<String, RgbaImage>,
}

impl Session {
    /// The index of the Figure a call names, or the Project's only Figure.
    fn index(&self, figure: Option<&FigureRef>) -> ExecResult<usize> {
        resolve_figure(self.history.project(), figure, None)
    }

    /// The Figure at `index`.
    fn figure(&self, index: usize) -> ExecResult<&Figure> {
        self.history
            .project()
            .figure(index)
            .map_err(|e| e.to_string())
    }

    /// Read the image of the Figure at `index` unless it is held already; returns its slug.
    fn load_image(&mut self, index: usize) -> ExecResult<String> {
        let figure = self.figure(index)?;
        let slug = figure.slug.clone();
        if !self.images.contains_key(&slug) {
            let image = figure
                .load_image(&self.file.figure_folder(figure))
                .map_err(|e| e.to_string())?
                .to_rgba8();
            self.images.insert(slug.clone(), image);
        }
        Ok(slug)
    }

    /// The image of the Figure at `index`.
    fn image(&mut self, index: usize) -> ExecResult<&RgbaImage> {
        let slug = self.load_image(index)?;
        self.images
            .get(&slug)
            .ok_or_else(|| "the Figure's image is not loaded".to_string())
    }

    /// Drop the images of Figures the Project no longer has.
    fn forget_gone_images(&mut self) {
        let project = self.history.project();
        self.images
            .retain(|slug, _| project.figures.iter().any(|f| f.slug == *slug));
    }

    /// The Project with the state of Figure 0; with several Figures, the note says so and how to
    /// reach the others.
    fn info(&self, note: Option<String>) -> ExecResult<ProjectInfo> {
        let info =
            ProjectInfo::new(self.file.folder(), &self.history, 0).map_err(|e| e.to_string())?;
        let count = self.history.project().figures.len();
        let many = (count > 1).then(|| {
            format!(
                "this Project has {count} Figures and this is the state of Figure 0: pass \
                 `figure` (an index or a slug from list_figures) to work on or read another"
            )
        });
        let note = match (note, many) {
            (Some(a), Some(b)) => Some(format!("{a}; {b}")),
            (a, b) => a.or(b),
        };
        Ok(ProjectInfo { note, ..info })
    }

    /// Save after a change. On failure the change is undone here (`before` comes back), and when
    /// the failed save had written part of the Project files (one Figure's `figure.json` but not
    /// `project.json`, say), the version from before the change is written back over them, so
    /// memory and disk agree. The message says whether they do. After a save that went through,
    /// the History forgets the steps that need a Figure folder the save deleted.
    fn save_or_roll_back(&mut self, before: History) -> ExecResult<()> {
        let stamp = self.file.stamp();
        let Err(e) = self.file.save_checked(self.history.project()) else {
            self.saved();
            return Ok(());
        };
        self.history = before;
        self.forget_gone_images();
        if self.file.stamp() == stamp {
            // Nothing the two-writer guard looks at was written.
            return Err(match e {
                IoError::ChangedOnDisk(_) => refusal(e),
                other => format!("could not save the Project files, nothing was changed: {other}"),
            });
        }
        let project = self.history.project();
        let put_back =
            self.file.save_checked(project).is_ok() || self.file.holds(project).unwrap_or(false);
        Err(if put_back {
            format!(
                "could not save the Project files ({e}); the files it had written in part were \
                 put back, so nothing was changed"
            )
        } else {
            format!(
                "could not save the Project files ({e}), nor put back the files it had written in \
                 part: the folder may hold part of this change, which this server undid. The next \
                 change or save writes this server's version over it"
            )
        })
    }

    /// The Project files were just written from the History's Project: forget what a Save that
    /// deleted a Figure's folder makes impossible, and the images of Figures that are gone.
    fn saved(&mut self) {
        let file = &self.file;
        self.history.prune(|p| file.has_images(p));
        self.forget_gone_images();
    }
}

/// The message of a refused save: for a change on disk, what probably happened and the two ways
/// on (Live mode, or reopening).
fn refusal(e: IoError) -> String {
    match e {
        IoError::ChangedOnDisk(folder) => format!(
            "refused: the Project files in `{}` (project.json or a figure.json) changed on disk \
             since this server opened or last saved them, so the Project is probably open in the \
             digiplot window (or another program wrote it). Nothing was changed or saved here. \
             To work on a Project open in the window, use Live mode: start the window with \
             `digiplot --control 7994` and this server with `digiplot-mcp --connect 7994`. Or \
             call open_project on the folder again to reload it as it is on disk now (this \
             server's undo history for it is dropped).",
            folder.display()
        ),
        other => format!("could not save the Project files: {other}"),
    }
}

/// The executor of Headless mode.
#[derive(Default)]
pub struct Headless {
    /// Open Projects, by canonical folder.
    sessions: BTreeMap<PathBuf, Session>,
    current: Option<PathBuf>,
}

/// The key of a Project folder: its canonical path when it exists, else its absolute path.
fn key(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder)
        .or_else(|_| std::path::absolute(folder))
        .unwrap_or_else(|_| folder.to_path_buf())
}

/// A user-given path made absolute (not canonical: no `\\?\` prefix on Windows), so the paths
/// returned and written into the `literarthur digitise` line work from any directory.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// A session on an opened or created Project; the image of its first Figure is read now, so a
/// Project whose image is missing is refused at once.
fn load(file: ProjectFile, project: digiplot_core::Project) -> ExecResult<Session> {
    let mut session = Session {
        file,
        history: History::new(project),
        images: BTreeMap::new(),
    };
    session.load_image(0)?;
    Ok(session)
}

impl Headless {
    pub fn new() -> Self {
        Self::default()
    }

    /// The Project in the folder `project` (it must be open here), else the current one.
    fn session(&mut self, project: Option<&Path>) -> ExecResult<&mut Session> {
        let Some(folder) = project else {
            return self
                .current
                .as_ref()
                .and_then(|k| self.sessions.get_mut(k))
                .ok_or_else(|| {
                    "no Project is open: call new_project with an image, or open_project with a \
                     Project folder (`<name>.digiplot`)"
                        .to_string()
                });
        };
        let folder = absolute(folder);
        let key = key(&folder);
        if !self.sessions.contains_key(&key) {
            return Err(unknown_project(&folder, &self.tabs()));
        }
        self.sessions
            .get_mut(&key)
            .ok_or_else(|| "the Project is no longer open".to_string())
    }

    /// The opened Projects, as a window lists its tabs: the current one is the active one.
    fn tabs(&self) -> Vec<TabInfo> {
        self.sessions
            .iter()
            .map(|(k, s)| TabInfo {
                folder: s.file.folder().to_path_buf(),
                name: s.history.project().name.clone(),
                active: self.current.as_ref() == Some(k),
                dirty: false,
            })
            .collect()
    }

    fn make_current(
        &mut self,
        key: PathBuf,
        session: Session,
        note: Option<String>,
    ) -> ExecResult<ProjectInfo> {
        let info = session.info(note)?;
        self.sessions.insert(key.clone(), session);
        self.current = Some(key);
        Ok(info)
    }
}

impl Executor for Headless {
    fn mode(&self) -> Mode {
        Mode::Headless
    }

    fn open_project(&mut self, folder: &Path) -> ExecResult<ProjectInfo> {
        let folder = absolute(folder);
        let key = key(&folder);
        if let Some(open) = self.sessions.get(&key) {
            let changed = open.file.changed_on_disk().map_err(|e| e.to_string())?;
            if !changed {
                let note = "this Project was already open here and its files are unchanged on \
                            disk: it is current again, with its undo history"
                    .to_string();
                let info = open.info(Some(note))?;
                self.current = Some(key);
                return Ok(info);
            }
        }
        let reloaded = self.sessions.contains_key(&key);
        let (file, project) = ProjectFile::open(&folder).map_err(|e| e.to_string())?;
        let session = load(file, project)?;
        let note = reloaded.then(|| {
            "the Project files had changed on disk: reloaded as they are now; the earlier undo \
             history of this Project is dropped"
                .to_string()
        });
        self.make_current(key, session, note)
    }

    fn new_project(&mut self, image: &Path, parent: &Path) -> ExecResult<ProjectInfo> {
        let (file, project) =
            ProjectFile::create(&absolute(image), &absolute(parent)).map_err(|e| match e {
                IoError::FolderExists(folder) => format!(
                    "`{}` already exists: open it with open_project, or create the new Project in \
                     another parent folder",
                    folder.display()
                ),
                other => other.to_string(),
            })?;
        let key = key(file.folder());
        let session = load(file, project)?;
        self.make_current(key, session, None)
    }

    fn list_tabs(&mut self) -> ExecResult<Vec<TabInfo>> {
        Ok(self.tabs())
    }

    fn state(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> ExecResult<ProjectInfo> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        ProjectInfo::new(s.file.folder(), &s.history, index).map_err(|e| e.to_string())
    }

    fn list_figures(&mut self, project: Option<&Path>) -> ExecResult<Vec<FigureInfo>> {
        let s = self.session(project)?;
        Ok(FigureInfo::list(s.history.project(), None))
    }

    fn add_figure(
        &mut self,
        project: Option<&Path>,
        image: &Path,
        name: Option<&str>,
    ) -> ExecResult<FigureAdded> {
        let s = self.session(project)?;
        let before = s.history.clone();
        let added =
            add_figure_from_file(&mut s.file, &mut s.history, &absolute(image), name, None)?;
        s.save_or_roll_back(before)?;
        Ok(added)
    }

    fn apply(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        op: Operation,
    ) -> ExecResult<OpOutcome> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        let slug = s.load_image(index)?;
        let before = s.history.clone();
        let outcome = apply_with_image(&mut s.history, index, op, s.images.get(&slug))
            .map_err(|e| e.to_string())?;
        if outcome.changed {
            s.save_or_roll_back(before)?;
        }
        Ok(outcome)
    }

    fn view(&mut self, request: ViewRequest) -> ExecResult<View> {
        let s = self.session(request.project.as_deref())?;
        let index = s.index(request.figure.as_ref())?;
        s.load_image(index)?;
        let figure = s.figure(index)?;
        let image = s
            .images
            .get(&figure.slug)
            .ok_or_else(|| "the Figure's image is not loaded".to_string())?;
        View::render(figure, image, request)
    }

    fn detect_axes(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> ExecResult<DetectedAxes> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        let crop = s.figure(index)?.crop;
        Ok(detect_axes(s.image(index)?, region.or(crop)))
    }

    fn image_colours(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> ExecResult<Vec<[u8; 3]>> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        let crop = s.figure(index)?.crop;
        Ok(image_colours(s.image(index)?, region.or(crop)))
    }

    fn undo(&mut self, project: Option<&Path>) -> ExecResult<Step> {
        let s = self.session(project)?;
        let before = s.history.clone();
        if !s.history.undo() {
            return Err("nothing to undo".into());
        }
        s.save_or_roll_back(before)?;
        Ok(Step {
            message: "undid the last change; saved".into(),
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
        })
    }

    fn redo(&mut self, project: Option<&Path>) -> ExecResult<Step> {
        let s = self.session(project)?;
        let before = s.history.clone();
        if !s.history.redo() {
            return Err("nothing to redo".into());
        }
        s.save_or_roll_back(before)?;
        Ok(Step {
            message: "redid the last undone change; saved".into(),
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
        })
    }

    fn save(&mut self, project: Option<&Path>) -> ExecResult<Saved> {
        let s = self.session(project)?;
        s.file.save_checked(s.history.project()).map_err(refusal)?;
        s.saved();
        Ok(Saved {
            message: "Project files saved (in Headless mode every change is saved at once)".into(),
            folder: s.file.folder().to_path_buf(),
        })
    }

    fn export(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> ExecResult<Exported> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        guard_unchanged(s)?;
        let figure = s.figure(index)?;
        Exported::write(figure, &s.file.figure_folder(figure))
    }

    fn export_csv(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        layout: CsvLayout,
    ) -> ExecResult<ExportedCsv> {
        let s = self.session(project)?;
        let index = s.index(figure)?;
        guard_unchanged(s)?;
        let figure = s.figure(index)?;
        ExportedCsv::write(figure, &s.file.figure_folder(figure), layout)
    }

    fn export_all(
        &mut self,
        project: Option<&Path>,
        folder: &Path,
        layout: CsvLayout,
    ) -> ExecResult<ExportedAll> {
        let s = self.session(project)?;
        guard_unchanged(s)?;
        ExportedAll::write(
            s.history.project(),
            s.file.folder(),
            &absolute(folder),
            layout,
        )
    }
}

/// An Export of what this server holds, while the Project files say something else, would be
/// evidence of a Project nobody sees: refuse like a save.
fn guard_unchanged(s: &Session) -> ExecResult<()> {
    if s.file.changed_on_disk().map_err(|e| e.to_string())? {
        return Err(refusal(IoError::ChangedOnDisk(
            s.file.folder().to_path_buf(),
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use digiplot_core::{CalibrationPoint, Point};
    use image::Rgba;

    /// A white 200 x 100 PNG with a red block, in a temporary folder; returns (dir, image path).
    fn image() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let mut img = RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255]));
        for x in 20..40 {
            for y in 20..40 {
                img.put_pixel(x, y, Rgba([230, 25, 75, 255]));
            }
        }
        let path = dir.path().join("fig.png");
        img.save(&path).unwrap();
        (dir, path)
    }

    fn add(h: &mut Headless, name: &str) -> ExecResult<OpOutcome> {
        h.apply(
            None,
            None,
            Operation::AddDataset {
                name: name.into(),
                colour: None,
            },
        )
    }

    fn on_disk(folder: &Path) -> digiplot_core::Project {
        digiplot_core::Project::open(folder).unwrap()
    }

    #[test]
    fn nothing_open_is_a_readable_error() {
        let mut h = Headless::new();
        let err = h.state(None, None).unwrap_err();
        assert!(
            err.contains("new_project") && err.contains("open_project"),
            "{err}"
        );
        assert!(
            add(&mut h, "OH")
                .unwrap_err()
                .contains("no Project is open")
        );
        assert!(h.undo(None).is_err() && h.export(None, None).is_err());
    }

    #[test]
    fn every_change_undo_and_redo_is_saved_at_once() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let info = h.new_project(&img, dir.path()).unwrap();
        assert!(info.folder.ends_with("fig.digiplot"));
        assert_eq!(
            (info.state.image_width, info.state.image_height),
            (200, 100)
        );

        add(&mut h, "OH").unwrap();
        assert_eq!(on_disk(&info.folder).figures[0].datasets.len(), 1);
        h.undo(None).unwrap();
        assert!(on_disk(&info.folder).figures[0].datasets.is_empty());
        let step = h.redo(None).unwrap();
        assert!(step.can_undo && !step.can_redo);
        assert_eq!(on_disk(&info.folder).figures[0].datasets.len(), 1);
        assert_eq!(h.redo(None).unwrap_err(), "nothing to redo");
        h.save(None).unwrap();
    }

    #[test]
    fn a_change_on_disk_is_refused_rolled_back_and_names_live_mode() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        add(&mut h, "OH").unwrap();

        // Someone else (the window) saves the Project.
        let mut theirs = on_disk(&folder);
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        let bytes = std::fs::read(folder.join("project.json")).unwrap();

        for err in [
            add(&mut h, "H2O2").unwrap_err(),
            h.undo(None).unwrap_err(),
            h.save(None).unwrap_err(),
            h.export(None, None).unwrap_err(),
        ] {
            assert!(err.contains("changed on disk"), "{err}");
            assert!(err.contains("Live mode"), "{err}");
            assert!(err.contains("--connect 7994"), "{err}");
        }
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
        // Memory rolled back too: only `OH`, and the undo step of `OH` still there.
        let state = h.state(None, None).unwrap().state;
        assert_eq!(state.datasets.len(), 1);
        assert!(state.can_undo);

        // Reopening reloads what is on disk.
        let info = h.open_project(&folder).unwrap();
        assert!(info.note.unwrap().contains("reloaded"));
        assert_eq!(info.state.datasets.len(), 2);
        assert!(!info.state.can_undo);
        add(&mut h, "H2O2").unwrap();
    }

    #[test]
    fn reopening_an_unchanged_project_keeps_its_history() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        add(&mut h, "OH").unwrap();
        let info = h.open_project(&folder).unwrap();
        assert!(info.state.can_undo);
        assert!(info.note.unwrap().contains("already open"));
    }

    #[test]
    fn a_named_project_is_acted_on_without_becoming_current_and_an_unknown_one_lists_them() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let first = h.new_project(&img, dir.path()).unwrap().folder;
        let other = tempfile::tempdir().unwrap();
        let second_image = other.path().join("second.png");
        std::fs::copy(&img, &second_image).unwrap();
        let second = h.new_project(&second_image, other.path()).unwrap().folder;

        let tabs = h.list_tabs().unwrap();
        assert_eq!(tabs.len(), 2);
        assert!(tabs.iter().all(|t| !t.dirty));
        let active: Vec<&str> = tabs
            .iter()
            .filter(|t| t.active)
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(active, ["second"], "the current Project is the active one");

        // An Operation on the other Project is saved there, and the current one is untouched.
        h.apply(
            Some(&first),
            None,
            Operation::AddDataset {
                name: "OH".into(),
                colour: None,
            },
        )
        .unwrap();
        assert_eq!(on_disk(&first).figures[0].datasets.len(), 1);
        assert!(on_disk(&second).figures[0].datasets.is_empty());
        assert_eq!(h.state(Some(&first), None).unwrap().state.datasets.len(), 1);
        assert!(h.state(None, None).unwrap().state.datasets.is_empty());
        assert!(
            h.list_tabs()
                .unwrap()
                .iter()
                .any(|t| t.active && t.name == "second")
        );
        h.undo(Some(&first)).unwrap();
        assert!(on_disk(&first).figures[0].datasets.is_empty());

        let nowhere = dir.path().join("nowhere.digiplot");
        let err = h.state(Some(&nowhere), None).unwrap_err();
        assert!(
            err.contains("nowhere.digiplot")
                && err.contains(&first.display().to_string())
                && err.contains("active"),
            "{err}"
        );
        assert!(h.export(Some(&nowhere), None).is_err());
    }

    #[test]
    fn new_project_over_an_existing_folder_points_to_open_project() {
        let (dir, img) = image();
        let mut h = Headless::new();
        h.new_project(&img, dir.path()).unwrap();
        let err = h.new_project(&img, dir.path()).unwrap_err();
        assert!(err.contains("open_project"), "{err}");
    }

    #[test]
    fn view_is_a_png_and_queries_read_the_image() {
        let (dir, img) = image();
        let mut h = Headless::new();
        h.new_project(&img, dir.path()).unwrap();
        let view = h.view(ViewRequest::default()).unwrap();
        assert_eq!(&view.png[1..4], b"PNG");
        assert_eq!((view.info.width, view.info.height), (200, 100));
        let colours = h.image_colours(None, None, None).unwrap();
        assert_eq!(colours.first(), Some(&[230, 25, 75]));
        let axes = h.detect_axes(None, None, None).unwrap();
        assert!(axes.x_axis.is_none());
        let err = h
            .view(ViewRequest {
                region: Some(CropRegion::new(500.0, 500.0, 10.0, 10.0).unwrap()),
                ..ViewRequest::default()
            })
            .unwrap_err();
        assert!(err.contains("outside"), "{err}");
    }

    #[test]
    fn trace_zones_are_saved_at_once_limit_auto_trace_and_show_in_the_view() {
        use digiplot_core::{ZoneMode, ZoneShape};
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        h.apply(
            None,
            None,
            Operation::AddDataset {
                name: "blob".into(),
                colour: Some(digiplot_core::ColourSpec::Hex("#e6194b".into())),
            },
        )
        .unwrap();
        let trace = |h: &mut Headless| {
            h.apply(
                None,
                None,
                Operation::AutoTrace {
                    dataset: "blob".into(),
                    kind: digiplot_core::TraceKind::Markers,
                    n: None,
                    metric: None,
                    tolerance: None,
                    replace: true,
                    sampling: digiplot_core::LineSampling::default(),
                    follow_hidden: None,
                },
            )
        };
        // The block sits at x 20..40: excluded, nothing is found; erased, it is found again.
        let zone = |mode| Operation::AddZone {
            dataset: 0.into(),
            mode,
            shape: ZoneShape::Rect {
                x: 0.0,
                y: 0.0,
                width: 60.0,
                height: 100.0,
            },
        };
        h.apply(None, None, zone(ZoneMode::Exclude)).unwrap();
        assert_eq!(
            on_disk(&folder).figures[0].datasets[0].zones.len(),
            1,
            "saved at once"
        );
        let err = trace(&mut h).unwrap_err();
        assert!(err.contains("found no"), "{err}");
        h.apply(None, None, zone(ZoneMode::Erase)).unwrap();
        assert_eq!(trace(&mut h).unwrap().new_points, [0]);
        // The view tints the zones of the dataset asked for.
        let plain = h.view(ViewRequest::default()).unwrap();
        let asked = ViewRequest {
            zones_of: Some("blob".into()),
            ..ViewRequest::default()
        };
        assert_eq!(h.view(asked).unwrap().info, plain.info);
        let err = h
            .view(ViewRequest {
                zones_of: Some("nope".into()),
                ..ViewRequest::default()
            })
            .unwrap_err();
        assert!(err.contains("nope"), "{err}");
        // Undo takes the last stamp back, and the file follows.
        h.undo(None).unwrap();
        h.undo(None).unwrap();
        assert_eq!(on_disk(&folder).figures[0].datasets[0].zones.len(), 1);
        h.apply(None, None, Operation::ClearZones { dataset: 0.into() })
            .unwrap();
        assert!(on_disk(&folder).figures[0].datasets[0].zones.is_empty());
    }

    #[test]
    fn a_save_that_fails_half_way_is_put_back_so_memory_and_disk_agree() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        add(&mut h, "OH").unwrap();
        let figure_json = folder.join("figures/fig/figure.json");
        let saved = std::fs::read(&figure_json).unwrap();

        // project.json cannot be replaced (a folder takes its temp file's name), but figure.json
        // can: a save writes the Figure's file, then fails.
        let blocker = folder.join("project.json.tmp");
        std::fs::create_dir(&blocker).unwrap();
        let err = add(&mut h, "H2O2").unwrap_err();
        assert!(
            err.contains("put back") && err.contains("nothing was changed"),
            "{err}"
        );
        // Memory and disk both hold the Project from before the change.
        let state = h.state(None, None).unwrap().state;
        assert_eq!(state.datasets.len(), 1);
        assert!(state.can_undo && !state.can_redo);
        assert_eq!(std::fs::read(&figure_json).unwrap(), saved);
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 1);
        // The server's own writes are no other writer's: once a save can go through, the next
        // change is saved.
        std::fs::remove_dir(&blocker).unwrap();
        add(&mut h, "H2O2").unwrap();
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 2);

        // A save that fails before writing anything says so too.
        std::fs::create_dir(folder.join("figures/fig/figure.json.tmp")).unwrap();
        let err = add(&mut h, "HO2").unwrap_err();
        assert!(
            err.contains("nothing was changed") && !err.contains("put back"),
            "{err}"
        );
        assert_eq!(h.state(None, None).unwrap().state.datasets.len(), 2);
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 2);
    }

    /// The names in `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_format_1_folder_opened_headless_is_migrated_at_its_first_change() {
        let (dir, img) = image();
        // A format-1 folder, as an older digiplot left it.
        let folder = dir.path().join("old.digiplot");
        std::fs::create_dir(&folder).unwrap();
        std::fs::copy(&img, folder.join("image.png")).unwrap();
        let v1 = r#"{"format_version": 1, "name": "old", "image_file": "image.png",
                     "image_width": 200, "image_height": 100}"#;
        std::fs::write(folder.join("project.json"), v1).unwrap();

        // Opening it, looking at it and a refused export write nothing.
        let mut h = Headless::new();
        let info = h.open_project(&folder).unwrap();
        assert_eq!(info.state.image_width, 200);
        h.view(ViewRequest::default()).unwrap();
        assert!(h.export(None, None).unwrap_err().contains("cannot export"));
        assert_eq!(names(&folder), ["image.png", "project.json"]);
        assert_eq!(
            std::fs::read_to_string(folder.join("project.json")).unwrap(),
            v1
        );

        // The first change is saved at once, so it migrates the folder to format 2.
        add(&mut h, "OH").unwrap();
        assert_eq!(
            names(&folder),
            ["figures", "project.json", "project.v1.json"]
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("project.v1.json")).unwrap(),
            v1
        );
        assert_eq!(
            names(&folder.join("figures/old")),
            ["figure.json", "image.png"]
        );
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 1);
        // The next changes, an undo and the Export work on the migrated folder.
        let p = |px, py, value| CalibrationPoint { px, py, value };
        h.apply(
            None,
            None,
            Operation::SetCalibration {
                x1: p(0.0, 100.0, 0.0),
                x2: p(200.0, 100.0, 2.0),
                y1: p(0.0, 100.0, 0.0),
                y2: p(0.0, 0.0, 1.0),
                x_scale: None,
                y_scale: None,
                rotation_correction: None,
            },
        )
        .unwrap();
        h.apply(
            None,
            None,
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![Point { px: 10.0, py: 50.0 }],
            },
        )
        .unwrap();
        h.undo(None).unwrap();
        h.redo(None).unwrap();
        let e = h.export(None, None).unwrap();
        assert_eq!(e.export, folder.join("figures/old/old.json"));
        assert_eq!(e.overlay, folder.join("figures/old/old.overlay.png"));
        assert!(e.export.is_file() && e.overlay.is_file());
        assert_eq!(on_disk(&folder).figures[0].datasets[0].points.len(), 1);
    }

    #[test]
    fn auto_trace_reads_the_loaded_image_and_export_writes_both_files() {
        let (dir, img) = image();
        let mut h = Headless::new();
        h.new_project(&img, dir.path()).unwrap();
        h.apply(
            None,
            None,
            Operation::AddDataset {
                name: "blob".into(),
                colour: Some(digiplot_core::ColourSpec::Hex("#e6194b".into())),
            },
        )
        .unwrap();
        let o = h
            .apply(
                None,
                None,
                Operation::AutoTrace {
                    dataset: 0.into(),
                    kind: digiplot_core::TraceKind::Markers,
                    n: None,
                    metric: None,
                    tolerance: None,
                    replace: false,
                    sampling: digiplot_core::LineSampling::default(),
                    follow_hidden: None,
                },
            )
            .unwrap();
        assert_eq!(o.new_points, [0]);
        // No Calibration yet: the export is refused with the reason.
        assert!(h.export(None, None).unwrap_err().contains("cannot export"));
        let p = |px, py, value| CalibrationPoint { px, py, value };
        h.apply(
            None,
            None,
            Operation::SetCalibration {
                x1: p(0.0, 100.0, 0.0),
                x2: p(200.0, 100.0, 2.0),
                y1: p(0.0, 100.0, 0.0),
                y2: p(0.0, 0.0, 1.0),
                x_scale: None,
                y_scale: None,
                rotation_correction: None,
            },
        )
        .unwrap();
        h.apply(
            None,
            None,
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![Point {
                    px: 100.0,
                    py: 50.0,
                }],
            },
        )
        .unwrap();
        let e = h.export(None, None).unwrap();
        assert!(e.export.is_file() && e.overlay.is_file());
        assert!(
            e.digitise_command
                .starts_with("literarthur digitise '<paper>' "),
            "{}",
            e.digitise_command
        );
    }

    /// A second image in `dir`, 200 x 100 with a blue block, as a file `name`.
    fn second_image(dir: &Path, name: &str) -> PathBuf {
        let mut img = RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255]));
        for x in 60..80 {
            for y in 50..70 {
                img.put_pixel(x, y, Rgba([0, 0, 255, 255]));
            }
        }
        let path = dir.join(name);
        img.save(&path).unwrap();
        path
    }

    #[test]
    fn two_figures_are_named_by_figure_and_a_call_without_it_lists_them() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        // One Figure: it is the default.
        add(&mut h, "OH").unwrap();
        let blue = second_image(dir.path(), "blue.png");
        let added = h.add_figure(None, &blue, Some("Fig. 2")).unwrap();
        assert_eq!(
            (added.figure.index, added.figure.slug.as_str()),
            (1, "blue")
        );
        assert_eq!(added.metadata.figure.as_deref(), Some("Fig. 2"));
        // Saved at once, with the Figure's own folder and image.
        assert_eq!(on_disk(&folder).figures.len(), 2);
        assert!(folder.join("figures/blue/image.png").is_file());
        assert!(folder.join("figures/blue/figure.json").is_file());

        let figures = h.list_figures(None).unwrap();
        assert_eq!(
            figures.iter().map(|f| f.slug.as_str()).collect::<Vec<_>>(),
            ["fig", "blue"]
        );
        assert!(figures.iter().all(|f| !f.active), "no window shows one");
        assert_eq!((figures[0].datasets, figures[1].datasets), (1, 0));

        // With two Figures a call that does not name one fails and lists them.
        for err in [
            add(&mut h, "H2O2").unwrap_err(),
            h.state(None, None).unwrap_err(),
            h.export(None, None).unwrap_err(),
            h.detect_axes(None, None, None).unwrap_err(),
            h.view(ViewRequest::default()).unwrap_err(),
        ] {
            assert!(
                err.contains("2 Figures")
                    && err.contains("0 `fig`")
                    && err.contains("1 `blue` (\"Fig. 2\")")
                    && err.contains("`figure`"),
                "{err}"
            );
        }
        let err = h
            .state(None, Some(&"nope".into()))
            .and(h.state(None, Some(&5.into())))
            .unwrap_err();
        assert!(err.contains("`blue`"), "{err}");
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 1);

        // An Operation on the second Figure, by slug and by index, is saved at once and leaves
        // the first one alone; the image is that Figure's own.
        let blue_ref: FigureRef = "blue".into();
        h.apply(
            None,
            Some(&blue_ref),
            Operation::AddDataset {
                name: "blob".into(),
                colour: Some(digiplot_core::ColourSpec::Hex("#0000ff".into())),
            },
        )
        .unwrap();
        let traced = h
            .apply(
                None,
                Some(&1.into()),
                Operation::AutoTrace {
                    dataset: "blob".into(),
                    kind: digiplot_core::TraceKind::Markers,
                    n: None,
                    metric: None,
                    tolerance: None,
                    replace: false,
                    sampling: digiplot_core::LineSampling::default(),
                    follow_hidden: None,
                },
            )
            .unwrap();
        assert_eq!(traced.new_points, [0]);
        let disk = on_disk(&folder);
        assert_eq!(disk.figures[0].datasets.len(), 1);
        assert_eq!(disk.figures[1].datasets[0].points.len(), 1);
        let (px, py) = (
            disk.figures[1].datasets[0].points[0].px,
            disk.figures[1].datasets[0].points[0].py,
        );
        assert!(
            (px - 70.0).abs() < 1.0 && (py - 60.0).abs() < 1.0,
            "{px} {py}"
        );
        let state = h.state(None, Some(&blue_ref)).unwrap().state;
        assert_eq!(
            (state.figure, state.figure_slug.as_str(), state.figure_count),
            (1, "blue", 2)
        );
        assert_eq!(state.datasets[0].name, "blob");
        // The red block is in Figure 0 only.
        let red = h.image_colours(None, Some(&0.into()), None).unwrap();
        assert_eq!(red.first(), Some(&[230, 25, 75]));
        let blues = h.image_colours(None, Some(&blue_ref), None).unwrap();
        assert_eq!(blues.first(), Some(&[0, 0, 255]));
        let view = h
            .view(ViewRequest {
                figure: Some(blue_ref.clone()),
                ..ViewRequest::default()
            })
            .unwrap();
        assert_eq!((view.info.width, view.info.height), (200, 100));
    }

    #[test]
    fn undoing_and_redoing_an_add_follows_the_saved_folders_and_a_new_figure_never_reuses_an_image()
    {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        let blue = second_image(dir.path(), "blue.png");
        h.add_figure(None, &blue, None).unwrap();
        // Use the second Figure's image, so it is cached.
        h.image_colours(None, Some(&1.into()), None).unwrap();

        // Undo takes the Figure out of the files and deletes its folder with the save.
        h.undo(None).unwrap();
        assert_eq!(on_disk(&folder).figures.len(), 1);
        assert!(!folder.join("figures/blue").exists());
        // The save pruned the History: nothing can bring back a Figure with no image.
        let state = h.state(None, None).unwrap().state;
        assert!(
            !state.can_redo,
            "the redo of the add needs a deleted folder"
        );
        assert_eq!(h.redo(None).unwrap_err(), "nothing to redo");

        // A new Figure from another file under the same name reads its own image.
        let other = tempfile::tempdir().unwrap();
        let green = other.path().join("blue.png");
        RgbaImage::from_pixel(50, 40, Rgba([0, 200, 0, 255]))
            .save(&green)
            .unwrap();
        let added = h.add_figure(None, &green, None).unwrap();
        assert_eq!(added.figure.slug, "blue");
        assert_eq!(
            (added.figure.image_width, added.figure.image_height),
            (50, 40)
        );
        let view = h
            .view(ViewRequest {
                figure: Some("blue".into()),
                ..ViewRequest::default()
            })
            .unwrap();
        assert_eq!((view.info.width, view.info.height), (50, 40));
    }

    #[test]
    fn a_figure_added_while_the_files_changed_on_disk_is_refused_and_leaves_nothing_listed() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        let mut theirs = on_disk(&folder);
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();

        let err = h
            .add_figure(None, &second_image(dir.path(), "blue.png"), None)
            .unwrap_err();
        assert!(
            err.contains("changed on disk") && err.contains("Live mode"),
            "{err}"
        );
        assert_eq!(h.list_figures(None).unwrap().len(), 1);
        assert_eq!(on_disk(&folder).figures.len(), 1);
        // A file that is not an image is refused with its name.
        let text = dir.path().join("note.png");
        std::fs::write(&text, "not an image").unwrap();
        let err = h.add_figure(None, &text, None).unwrap_err();
        assert!(err.contains("note.png"), "{err}");
    }

    #[test]
    fn csv_and_export_all_write_per_figure_files() {
        let (dir, img) = image();
        let mut h = Headless::new();
        let folder = h.new_project(&img, dir.path()).unwrap().folder;
        h.add_figure(None, &second_image(dir.path(), "blue.png"), Some("Fig. 2"))
            .unwrap();
        let (fig, blue): (FigureRef, FigureRef) = (0.into(), "blue".into());
        let p = |px, py, value| CalibrationPoint { px, py, value };
        for figure in [&fig, &blue] {
            h.apply(
                None,
                Some(figure),
                Operation::SetCalibration {
                    x1: p(0.0, 100.0, 0.0),
                    x2: p(200.0, 100.0, 2.0),
                    y1: p(0.0, 100.0, 0.0),
                    y2: p(0.0, 0.0, 1.0),
                    x_scale: None,
                    y_scale: None,
                    rotation_correction: None,
                },
            )
            .unwrap();
        }
        // Only the second Figure has a point: the first is left out of export_all.
        h.apply(
            None,
            Some(&blue),
            Operation::AddDataset {
                name: "OH".into(),
                colour: None,
            },
        )
        .unwrap();
        h.apply(
            None,
            Some(&blue),
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![Point {
                    px: 100.0,
                    py: 50.0,
                }],
            },
        )
        .unwrap();

        let csv = h.export_csv(None, Some(&blue), CsvLayout::Long).unwrap();
        assert_eq!(csv.csv, folder.join("figures/blue/fig-2.csv"));
        assert_eq!(csv.text, "dataset,x,y\nOH,1.0,0.5\n");
        assert_eq!(std::fs::read_to_string(&csv.csv).unwrap(), csv.text);
        let err = h.export_csv(None, None, CsvLayout::Long).unwrap_err();
        assert!(err.contains("2 Figures"), "{err}");

        let out = dir.path().join("all");
        let all = h.export_all(None, &out, CsvLayout::Wpd).unwrap();
        let names: Vec<String> = all
            .written
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["fig-2.json", "fig-2.csv", "fig-2.overlay.png"]);
        assert!(all.written.iter().all(|p| p.is_file()));
        assert_eq!(all.skipped.len(), 1);
        assert_eq!(
            (
                all.skipped[0].figure.as_str(),
                all.skipped[0].reason.as_str()
            ),
            ("fig", "no points")
        );
        // The Export of one Figure goes into its own folder.
        let e = h.export(None, Some(&blue)).unwrap();
        assert_eq!(e.export, folder.join("figures/blue/fig-2.json"));
    }
}
