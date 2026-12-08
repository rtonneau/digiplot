//! Headless mode: the tools work on Project folders, with no window (ADR 0005).
//!
//! [`Headless`] keeps every Project it opened with a [`History`] (undo and redo last as long as
//! the server) and the decoded image, and one of them is current. Every change is saved to the
//! Project files at once through the two-writer guard ([`ProjectFile::save_checked`]), so a
//! format-1 folder is migrated to format 2 at its first change; when the files changed on disk
//! (the Project is probably open in the digiplot window), the change is refused and rolled back,
//! and the message names Live mode as the way to work on it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use digiplot_core::control::unknown_project;
use digiplot_core::{
    CropRegion, DetectedAxes, Figure, History, IoError, OpOutcome, Operation, ProjectFile,
    RgbaImage, apply_with_image, detect_axes, image_colours,
};

use crate::tools::{
    ExecResult, Executor, Exported, Mode, ProjectInfo, Saved, Step, TabInfo, View, ViewRequest,
};

/// The Figure every tool acts on, until a tool can name another one.
const FIGURE: usize = 0;

/// One open Project.
struct Session {
    file: ProjectFile,
    history: History,
    image: RgbaImage,
}

impl Session {
    /// The Figure the tools act on.
    fn figure(&self) -> ExecResult<&Figure> {
        self.history
            .project()
            .figure(FIGURE)
            .map_err(|e| e.to_string())
    }

    fn info(&self, note: Option<String>) -> ExecResult<ProjectInfo> {
        let info = ProjectInfo::new(self.file.folder(), &self.history, FIGURE)
            .map_err(|e| e.to_string())?;
        Ok(ProjectInfo { note, ..info })
    }

    /// Save after a change. On failure the change is undone here (`before` comes back), and when
    /// the failed save had written part of the Project files (one Figure's `figure.json` but not
    /// `project.json`, say), the version from before the change is written back over them, so
    /// memory and disk agree. The message says whether they do.
    fn save_or_roll_back(&mut self, before: History) -> ExecResult<()> {
        let stamp = self.file.stamp();
        let Err(e) = self.file.save_checked(self.history.project()) else {
            return Ok(());
        };
        self.history = before;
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

fn load(file: ProjectFile, project: digiplot_core::Project) -> ExecResult<Session> {
    let figure = project.figure(FIGURE).map_err(|e| e.to_string())?;
    let image = figure
        .load_image(&file.figure_folder(figure))
        .map_err(|e| e.to_string())?
        .to_rgba8();
    Ok(Session {
        file,
        history: History::new(project),
        image,
    })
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

    fn state(&mut self, project: Option<&Path>) -> ExecResult<ProjectInfo> {
        self.session(project)?.info(None)
    }

    fn apply(&mut self, project: Option<&Path>, op: Operation) -> ExecResult<OpOutcome> {
        let s = self.session(project)?;
        let before = s.history.clone();
        let outcome = apply_with_image(&mut s.history, FIGURE, op, Some(&s.image))
            .map_err(|e| e.to_string())?;
        if outcome.changed {
            s.save_or_roll_back(before)?;
        }
        Ok(outcome)
    }

    fn view(&mut self, request: ViewRequest) -> ExecResult<View> {
        let s = self.session(request.project.as_deref())?;
        View::render(s.figure()?, &s.image, request)
    }

    fn detect_axes(
        &mut self,
        project: Option<&Path>,
        region: Option<CropRegion>,
    ) -> ExecResult<DetectedAxes> {
        let s = self.session(project)?;
        Ok(detect_axes(&s.image, region.or(s.figure()?.crop)))
    }

    fn image_colours(
        &mut self,
        project: Option<&Path>,
        region: Option<CropRegion>,
    ) -> ExecResult<Vec<[u8; 3]>> {
        let s = self.session(project)?;
        Ok(image_colours(&s.image, region.or(s.figure()?.crop)))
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
        Ok(Saved {
            message: "project.json saved (in Headless mode every change is saved at once)".into(),
            folder: s.file.folder().to_path_buf(),
        })
    }

    fn export(&mut self, project: Option<&Path>) -> ExecResult<Exported> {
        let s = self.session(project)?;
        // An Export of what this server holds, while project.json says something else, would
        // be evidence of a Project nobody sees: refuse like a save.
        if s.file.changed_on_disk().map_err(|e| e.to_string())? {
            return Err(refusal(IoError::ChangedOnDisk(
                s.file.folder().to_path_buf(),
            )));
        }
        let figure = s.figure()?;
        Exported::write(figure, &s.file.figure_folder(figure))
    }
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
        let err = h.state(None).unwrap_err();
        assert!(
            err.contains("new_project") && err.contains("open_project"),
            "{err}"
        );
        assert!(
            add(&mut h, "OH")
                .unwrap_err()
                .contains("no Project is open")
        );
        assert!(h.undo(None).is_err() && h.export(None).is_err());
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
            h.export(None).unwrap_err(),
        ] {
            assert!(err.contains("changed on disk"), "{err}");
            assert!(err.contains("Live mode"), "{err}");
            assert!(err.contains("--connect 7994"), "{err}");
        }
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
        // Memory rolled back too: only `OH`, and the undo step of `OH` still there.
        let state = h.state(None).unwrap().state;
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
            Operation::AddDataset {
                name: "OH".into(),
                colour: None,
            },
        )
        .unwrap();
        assert_eq!(on_disk(&first).figures[0].datasets.len(), 1);
        assert!(on_disk(&second).figures[0].datasets.is_empty());
        assert_eq!(h.state(Some(&first)).unwrap().state.datasets.len(), 1);
        assert!(h.state(None).unwrap().state.datasets.is_empty());
        assert!(
            h.list_tabs()
                .unwrap()
                .iter()
                .any(|t| t.active && t.name == "second")
        );
        h.undo(Some(&first)).unwrap();
        assert!(on_disk(&first).figures[0].datasets.is_empty());

        let nowhere = dir.path().join("nowhere.digiplot");
        let err = h.state(Some(&nowhere)).unwrap_err();
        assert!(
            err.contains("nowhere.digiplot")
                && err.contains(&first.display().to_string())
                && err.contains("active"),
            "{err}"
        );
        assert!(h.export(Some(&nowhere)).is_err());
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
        let colours = h.image_colours(None, None).unwrap();
        assert_eq!(colours.first(), Some(&[230, 25, 75]));
        let axes = h.detect_axes(None, None).unwrap();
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
            Operation::AddDataset {
                name: "blob".into(),
                colour: Some(digiplot_core::ColourSpec::Hex("#e6194b".into())),
            },
        )
        .unwrap();
        let trace = |h: &mut Headless| {
            h.apply(
                None,
                Operation::AutoTrace {
                    dataset: "blob".into(),
                    kind: digiplot_core::TraceKind::Markers,
                    n: None,
                    metric: None,
                    tolerance: None,
                    replace: true,
                    sampling: digiplot_core::LineSampling::default(),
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
        h.apply(None, zone(ZoneMode::Exclude)).unwrap();
        assert_eq!(
            on_disk(&folder).figures[0].datasets[0].zones.len(),
            1,
            "saved at once"
        );
        let err = trace(&mut h).unwrap_err();
        assert!(err.contains("found no"), "{err}");
        h.apply(None, zone(ZoneMode::Erase)).unwrap();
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
        h.apply(None, Operation::ClearZones { dataset: 0.into() })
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
        let state = h.state(None).unwrap().state;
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
        assert_eq!(h.state(None).unwrap().state.datasets.len(), 2);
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
        assert!(h.export(None).unwrap_err().contains("cannot export"));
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
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![Point { px: 10.0, py: 50.0 }],
            },
        )
        .unwrap();
        h.undo(None).unwrap();
        h.redo(None).unwrap();
        let e = h.export(None).unwrap();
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
            Operation::AddDataset {
                name: "blob".into(),
                colour: Some(digiplot_core::ColourSpec::Hex("#e6194b".into())),
            },
        )
        .unwrap();
        let o = h
            .apply(
                None,
                Operation::AutoTrace {
                    dataset: 0.into(),
                    kind: digiplot_core::TraceKind::Markers,
                    n: None,
                    metric: None,
                    tolerance: None,
                    replace: false,
                    sampling: digiplot_core::LineSampling::default(),
                },
            )
            .unwrap();
        assert_eq!(o.new_points, [0]);
        // No Calibration yet: the export is refused with the reason.
        assert!(h.export(None).unwrap_err().contains("cannot export"));
        let p = |px, py, value| CalibrationPoint { px, py, value };
        h.apply(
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
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![Point {
                    px: 100.0,
                    py: 50.0,
                }],
            },
        )
        .unwrap();
        let e = h.export(None).unwrap();
        assert!(e.export.is_file() && e.overlay.is_file());
        assert!(
            e.digitise_command
                .starts_with("literarthur digitise '<paper>' "),
            "{}",
            e.digitise_command
        );
    }
}
