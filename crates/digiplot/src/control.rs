//! The window's side of the Control port (ADR 0005, Live mode): what a request from
//! `digiplot-mcp --connect <port>` does to the open Project, and the `--control` command line.
//!
//! [`dispatch`] is Slint-free, so it is unit-tested without a window. `main.rs` binds the port,
//! and its listener thread hands each request to the UI thread (`slint::invoke_from_event_loop`),
//! which runs [`dispatch`] on the App's Session, follows the [`Change`], refreshes the window and
//! sends the reply back. A change goes through the window's History exactly as a user's edit: one
//! undo step that Ctrl+Z takes back, and the Project is unsaved until the agent's `save` or the
//! user's Save. Nothing here discards the user's unsaved work or writes over a `project.json`
//! changed on disk: such requests are refused with a message for the agent.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use digiplot_core::control::{
    DEFAULT_PORT, Exported, Hello, ProjectInfo, Reply, Request, Saved, Step, View,
};
use digiplot_core::{
    IoError, Operation, Project, ProjectFile, apply_with_image, detect_axes, image_colours,
};

use crate::Session;

/// What a request changed, for the window to follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing in the Project: a query, a save or an export, a refused or no-op request.
    None,
    /// One History step (an Operation, an undo or a redo), and which parts it touched.
    Edited { crop: bool, calibration: bool },
    /// Another Project is open: show its image and start afresh, as after Open.
    Loaded,
}

/// A request's reply, what it changed, and what to tell the user.
#[derive(Debug)]
pub struct Handled {
    pub reply: Reply,
    pub change: Change,
    /// The status line's new text; `None` keeps the current one (queries and refusals).
    pub status: Option<String>,
}

impl Handled {
    fn reply(reply: Reply) -> Self {
        Self {
            reply,
            change: Change::None,
            status: None,
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self::reply(Reply::Error(message.into()))
    }
}

const NO_PROJECT: &str = "the digiplot window has no Project open: call open_project with a \
    Project folder or new_project with an image (or ask the user to open one)";

/// Run one request on the window's Project (`None` when none is open).
pub fn dispatch(session: &mut Option<Session>, request: Request) -> Handled {
    match request {
        Request::Hello => Handled::reply(Reply::Hello(Hello::this())),
        Request::OpenProject { folder } => open_project(session, &folder),
        Request::NewProject { image, parent } => new_project(session, &image, &parent),
        Request::State => with(session, |s| {
            Handled::reply(Reply::Project(Box::new(info(s, None))))
        }),
        Request::Apply { op } => with(session, |s| apply(s, op)),
        Request::View(request) => with(session, |s| {
            match View::render(s.project(), &s.image, request) {
                Ok(view) => Handled::reply(Reply::View(view)),
                Err(e) => Handled::error(e),
            }
        }),
        Request::DetectAxes { region } => with(session, |s| {
            let region = region.or(s.project().crop);
            Handled::reply(Reply::Axes(detect_axes(&s.image, region)))
        }),
        Request::ImageColours { region } => with(session, |s| {
            let region = region.or(s.project().crop);
            Handled::reply(Reply::Colours(image_colours(&s.image, region)))
        }),
        Request::Undo => with(session, |s| step(s, true)),
        Request::Redo => with(session, |s| step(s, false)),
        Request::Save => with(session, save),
        Request::Export => with(session, |s| export(s)),
    }
}

fn with(session: &mut Option<Session>, f: impl FnOnce(&mut Session) -> Handled) -> Handled {
    match session {
        Some(s) => f(s),
        None => Handled::error(NO_PROJECT),
    }
}

/// A path for the agent: absolute, since its working directory is not the window's.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => absolute(a) == absolute(b),
    }
}

fn info(s: &Session, note: Option<String>) -> ProjectInfo {
    ProjectInfo {
        unsaved: s.is_dirty(),
        note,
        ..ProjectInfo::new(&absolute(s.folder()), &s.history)
    }
}

/// The refusal of a request that would replace a Project with unsaved changes.
fn unsaved(s: &Session) -> String {
    format!(
        "the window has unsaved changes to `{}`, so nothing was opened (they are not lost): call \
         save first, or ask the user to save or discard them, then try again",
        s.project().name
    )
}

fn apply(s: &mut Session, op: Operation) -> Handled {
    let (crop, calibration) = (s.project().crop, s.project().calibration.clone());
    match apply_with_image(&mut s.history, op, Some(&s.image)) {
        Ok(outcome) if outcome.changed => Handled {
            change: Change::Edited {
                crop: s.project().crop != crop,
                calibration: s.project().calibration != calibration,
            },
            status: Some(format!("Agent: {}. Ctrl+Z undoes it.", outcome.message)),
            reply: Reply::Outcome(outcome),
        },
        Ok(outcome) => Handled::reply(Reply::Outcome(outcome)),
        Err(e) => Handled::error(e.to_string()),
    }
}

/// Undo (`back`) or redo one step of the window's History, whoever made it.
fn step(s: &mut Session, back: bool) -> Handled {
    let (crop, calibration) = (s.project().crop, s.project().calibration.clone());
    let done = if back {
        s.history.undo()
    } else {
        s.history.redo()
    };
    if !done {
        return Handled::error(if back {
            "nothing to undo"
        } else {
            "nothing to redo"
        });
    }
    let what = if back {
        "undid the last change in the window, as Ctrl+Z does"
    } else {
        "redid the last undone change in the window, as Ctrl+Y does"
    };
    let saved = if s.is_dirty() {
        "not saved yet: call save, or the user saves"
    } else {
        "the window now matches project.json"
    };
    Handled {
        reply: Reply::Step(Step {
            message: format!("{what}; {saved}"),
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
        }),
        change: Change::Edited {
            crop: s.project().crop != crop,
            calibration: s.project().calibration != calibration,
        },
        status: Some(
            if back {
                "Agent: undone. Ctrl+Y redoes it."
            } else {
                "Agent: redone. Ctrl+Z undoes it."
            }
            .into(),
        ),
    }
}

/// The agent's save: through the two-writer guard, never over a file changed on disk (only the
/// user may agree to that, in the window's own Save).
fn save(s: &mut Session) -> Handled {
    let folder = absolute(s.folder());
    let project = s.project().clone();
    match s.file.save_checked(&project) {
        Ok(()) => {
            s.saved = project;
            Handled {
                reply: Reply::Saved(Saved {
                    message: "project.json saved, as the user's Save does".into(),
                    folder: folder.clone(),
                }),
                change: Change::None,
                status: Some(format!("Agent saved {}.", folder.display())),
            }
        }
        Err(IoError::ChangedOnDisk(_)) if project != s.saved => Handled::error(format!(
            "refused: project.json in `{}` changed on disk since the window opened or last saved \
             it (another program wrote it, perhaps digiplot-mcp in Headless mode). Nothing was \
             saved, and the window keeps its unsaved changes. Ask the user which version to \
             keep: saving from the window asks them whether to overwrite the file.",
            folder.display()
        )),
        Err(IoError::ChangedOnDisk(_)) => Handled::error(format!(
            "refused: project.json in `{}` changed on disk since the window opened or last saved \
             it (another program wrote it, perhaps digiplot-mcp in Headless mode), and the \
             window has no unsaved changes. Nothing was saved. Call open_project on the same \
             folder to reload the newer file into the window.",
            folder.display()
        )),
        Err(e) => Handled::error(format!(
            "could not save project.json in `{}`: {e}",
            folder.display()
        )),
    }
}

fn export(s: &Session) -> Handled {
    match Exported::write(s.project(), &absolute(s.folder())) {
        Ok(exported) => Handled {
            status: Some(format!("Agent exported {}.", exported.export.display())),
            reply: Reply::Exported(exported),
            change: Change::None,
        },
        Err(e) => Handled::error(e),
    }
}

fn open_project(session: &mut Option<Session>, folder: &Path) -> Handled {
    let mut note = None;
    if let Some(s) = session.as_ref() {
        if same_folder(s.folder(), folder) {
            let changed = match s.file.changed_on_disk() {
                Ok(changed) => changed,
                Err(e) => return Handled::error(e.to_string()),
            };
            let kept = match (s.is_dirty(), changed) {
                (false, false) => Some(
                    "this Project is already open in the window: nothing reloaded, its undo \
                     history kept",
                ),
                (true, false) => Some(
                    "this Project is already open in the window, with unsaved changes: nothing \
                     reloaded",
                ),
                (true, true) => Some(
                    "this Project is already open in the window, with unsaved changes, and \
                     project.json also changed on disk since (another writer): the window keeps \
                     its version; the save tool is refused, and the user's Save asks before \
                     overwriting",
                ),
                (false, true) => None,
            };
            if let Some(kept) = kept {
                return Handled::reply(Reply::Project(Box::new(info(s, Some(kept.into())))));
            }
            note = Some(
                "project.json had changed on disk: reloaded as it is now; the window's undo \
                 history of it is dropped"
                    .to_string(),
            );
        } else if s.is_dirty() {
            return Handled::error(unsaved(s));
        }
    }
    match ProjectFile::open(folder) {
        Ok((file, project)) => load(session, file, project, "Agent opened", note),
        Err(e) => Handled::error(format!("cannot open `{}`: {e}", folder.display())),
    }
}

fn new_project(session: &mut Option<Session>, image: &Path, parent: &Path) -> Handled {
    if let Some(s) = session.as_ref().filter(|s| s.is_dirty()) {
        return Handled::error(unsaved(s));
    }
    match ProjectFile::create(image, parent) {
        Ok((file, project)) => load(session, file, project, "Agent created", None),
        Err(IoError::FolderExists(folder)) => Handled::error(format!(
            "`{}` already exists: open it with open_project, or create the new Project in another \
             parent folder",
            folder.display()
        )),
        Err(e) => Handled::error(e.to_string()),
    }
}

fn load(
    session: &mut Option<Session>,
    file: ProjectFile,
    project: Project,
    verb: &str,
    note: Option<String>,
) -> Handled {
    let folder = file.folder().to_path_buf();
    match Session::new(file, project) {
        Ok(s) => {
            let s = session.insert(s);
            Handled {
                reply: Reply::Project(Box::new(info(s, note))),
                change: Change::Loaded,
                status: Some(format!("{verb} {}.", folder.display())),
            }
        }
        Err(e) => Handled::error(format!(
            "cannot read the image of `{}`: {e}",
            folder.display()
        )),
    }
}

// ---------------------------------------------------------------------------------------------
// The command line.
// ---------------------------------------------------------------------------------------------

/// What `digiplot [--control [<port>]] [<folder>]` asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommandLine {
    /// The Project folder to open at start.
    pub folder: Option<PathBuf>,
    /// Listen on this Control port (127.0.0.1) for `digiplot-mcp --connect`.
    pub control: Option<u16>,
}

pub const USAGE: &str = "digiplot [--control [<port>]] [<name>.digiplot]";

fn port(text: &str) -> Result<u16, String> {
    text.parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| format!("--control needs a port from 1 to 65535, not `{text}`"))
}

/// Read the command line (without the program name). `--control` takes the next argument as its
/// port only if it is a number, else the default port ([`DEFAULT_PORT`]); `--control=<port>` too.
pub fn parse_command_line(args: impl IntoIterator<Item = OsString>) -> Result<CommandLine, String> {
    let mut line = CommandLine::default();
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        let text = arg.to_str();
        if text == Some("--control") {
            let numeric = args
                .peek()
                .and_then(|a| a.to_str())
                .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()));
            line.control = Some(match args.next_if(|_| numeric) {
                Some(value) => port(&value.to_string_lossy())?,
                None => DEFAULT_PORT,
            });
        } else if let Some(value) = text.and_then(|t| t.strip_prefix("--control=")) {
            line.control = Some(port(value)?);
        } else if let Some(option) = text.filter(|t| t.starts_with('-')) {
            return Err(format!("unknown option `{option}`; usage: {USAGE}"));
        } else if line.folder.is_some() {
            return Err(format!(
                "only one Project folder can be opened at start; usage: {USAGE}"
            ));
        } else {
            line.folder = Some(PathBuf::from(arg));
        }
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use digiplot_core::control::{Remote, ViewRequest, bind, serve};
    use digiplot_core::{CalibrationPoint, ColourSpec, CropRegion, RgbaImage, TraceKind};

    use super::*;

    const RED: [u8; 3] = [230, 25, 75];

    /// A white 120 x 80 PNG with a red 10 px block at (50, 30), in `dir`.
    fn plot(dir: &Path) -> PathBuf {
        let (w, h) = (120u32, 80u32);
        let mut pixels = vec![255u8; (w * h * 4) as usize];
        for y in 30..40 {
            for x in 50..60 {
                let i = ((y * w + x) * 4) as usize;
                pixels[i..i + 3].copy_from_slice(&RED);
            }
        }
        let path = dir.join("fig.png");
        RgbaImage::from_raw(w, h, pixels)
            .unwrap()
            .save(&path)
            .unwrap();
        path
    }

    /// A window with a new Project made from [`plot`] in `dir`.
    fn window(dir: &Path) -> Option<Session> {
        let mut session = None;
        let handled = dispatch(
            &mut session,
            Request::NewProject {
                image: plot(dir),
                parent: dir.to_path_buf(),
            },
        );
        assert_eq!(handled.change, Change::Loaded, "{:?}", handled.reply);
        session
    }

    fn apply_op(op: Operation) -> Request {
        Request::Apply { op }
    }

    fn add(name: &str) -> Request {
        apply_op(Operation::AddDataset {
            name: name.into(),
            colour: Some(ColourSpec::Rgb(RED)),
        })
    }

    fn error(handled: Handled) -> String {
        match handled.reply {
            Reply::Error(message) => {
                assert_eq!(handled.change, Change::None, "a refusal changes nothing");
                message
            }
            other => panic!("expected an error, got {other:?}"),
        }
    }

    fn project_info(handled: &Handled) -> &ProjectInfo {
        match &handled.reply {
            Reply::Project(info) => info,
            other => panic!("expected a project, got {other:?}"),
        }
    }

    fn s(session: &mut Option<Session>) -> &mut Session {
        session.as_mut().expect("a Project is open")
    }

    fn on_disk(folder: &Path) -> Project {
        Project::open(folder).unwrap()
    }

    #[test]
    fn without_a_project_requests_say_how_to_open_one_and_hello_answers() {
        let mut none = None;
        let err = error(dispatch(&mut none, Request::State));
        assert!(
            err.contains("open_project") && err.contains("new_project"),
            "{err}"
        );
        assert!(error(dispatch(&mut none, add("OH"))).contains("no Project open"));
        assert_eq!(
            dispatch(&mut none, Request::Hello).reply,
            Reply::Hello(Hello::this())
        );
    }

    #[test]
    fn an_agent_edit_is_one_undo_step_that_ctrl_z_takes_back_and_leaves_the_project_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        assert!(!s(&mut session).is_dirty());

        let handled = dispatch(&mut session, add("OH"));
        assert_eq!(
            handled.change,
            Change::Edited {
                crop: false,
                calibration: false
            }
        );
        assert!(handled.status.unwrap().contains("Ctrl+Z"));
        match handled.reply {
            Reply::Outcome(o) => assert!(o.changed && o.dataset == Some(0)),
            other => panic!("{other:?}"),
        }
        assert!(
            s(&mut session).is_dirty(),
            "the window's title gets its `*`"
        );
        let state = dispatch(&mut session, Request::State);
        assert!(project_info(&state).unsaved);
        // Nothing written yet: the agent's edit is saved like a user's, by Save.
        assert!(on_disk(s(&mut session).folder()).datasets.is_empty());

        // Ctrl+Z in the window (App::history_step) takes it back in one step.
        let s0 = s(&mut session);
        assert!(s0.history.undo());
        assert!(s0.project().datasets.is_empty());
        assert!(!s0.is_dirty());
        assert!(!s0.history.can_undo());
        assert!(s0.history.redo());

        // Which parts changed, for the window to re-frame or refresh the Calibration panel.
        let handled = dispatch(
            &mut session,
            apply_op(Operation::SetCrop {
                x: 10.0,
                y: 10.0,
                width: 80.0,
                height: 60.0,
            }),
        );
        assert_eq!(
            handled.change,
            Change::Edited {
                crop: true,
                calibration: false
            }
        );
        let handled = dispatch(
            &mut session,
            apply_op(Operation::SetAxisScales {
                x_scale: Some(digiplot_core::AxisScale::Log10),
                y_scale: None,
            }),
        );
        assert_eq!(
            handled.change,
            Change::Edited {
                crop: false,
                calibration: true
            }
        );

        // A no-op is no step and no change; a refusal leaves the History as it was.
        let before = s(&mut session).history.clone();
        let handled = dispatch(
            &mut session,
            apply_op(Operation::SetAxisScales {
                x_scale: Some(digiplot_core::AxisScale::Log10),
                y_scale: None,
            }),
        );
        assert_eq!((handled.change, handled.status), (Change::None, None));
        let err = error(dispatch(
            &mut session,
            apply_op(Operation::RemoveDataset { dataset: 5.into() }),
        ));
        assert!(err.contains("no dataset with index 5"), "{err}");
        assert_eq!(s(&mut session).history, before);
    }

    #[test]
    fn undo_and_redo_requests_step_the_windows_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        assert_eq!(
            error(dispatch(&mut session, Request::Undo)),
            "nothing to undo"
        );
        dispatch(&mut session, add("OH"));
        let handled = dispatch(&mut session, Request::Undo);
        assert!(matches!(handled.change, Change::Edited { .. }));
        match handled.reply {
            Reply::Step(step) => {
                assert!(!step.can_undo && step.can_redo);
                assert!(
                    step.message.contains("matches project.json"),
                    "{}",
                    step.message
                );
            }
            other => panic!("{other:?}"),
        }
        match dispatch(&mut session, Request::Redo).reply {
            Reply::Step(step) => {
                assert!(step.message.contains("not saved yet"), "{}", step.message)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            error(dispatch(&mut session, Request::Redo)),
            "nothing to redo"
        );
        assert_eq!(s(&mut session).project().datasets.len(), 1);
    }

    #[test]
    fn save_writes_project_json_and_never_over_a_file_changed_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        let folder = s(&mut session).folder().to_path_buf();
        dispatch(&mut session, add("OH"));
        let handled = dispatch(&mut session, Request::Save);
        assert!(handled.status.is_some());
        match handled.reply {
            Reply::Saved(saved) => assert!(saved.folder.is_absolute()),
            other => panic!("{other:?}"),
        }
        assert!(!s(&mut session).is_dirty());
        assert_eq!(on_disk(&folder).datasets.len(), 1);

        // Another writer (digiplot-mcp in Headless mode) saves the folder; the window edits on.
        let mut theirs = on_disk(&folder);
        theirs.add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        let bytes = std::fs::read(folder.join("project.json")).unwrap();
        dispatch(&mut session, add("H2O2"));
        let err = error(dispatch(&mut session, Request::Save));
        assert!(
            err.contains("changed on disk") && err.contains("overwrite"),
            "{err}"
        );
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
        assert!(s(&mut session).is_dirty(), "the window keeps its changes");

        // A clean window over a file changed on disk is told to reload, not to overwrite.
        dispatch(&mut session, Request::Undo);
        assert!(!s(&mut session).is_dirty());
        let err = error(dispatch(&mut session, Request::Save));
        assert!(
            err.contains("open_project") && !err.contains("overwrite"),
            "{err}"
        );
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
    }

    #[test]
    fn open_and_new_never_drop_unsaved_changes_and_a_clean_project_changed_on_disk_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        let folder = s(&mut session).folder().to_path_buf();
        let other_dir = tempfile::tempdir().unwrap();
        let other = window(other_dir.path()).unwrap().folder().to_path_buf();

        // Unsaved changes: another Project is refused, and so is a new one.
        dispatch(&mut session, add("OH"));
        let err = error(dispatch(
            &mut session,
            Request::OpenProject {
                folder: other.clone(),
            },
        ));
        assert!(
            err.contains("unsaved changes") && err.contains("save"),
            "{err}"
        );
        let err = error(dispatch(
            &mut session,
            Request::NewProject {
                image: plot(other_dir.path()),
                parent: other_dir.path().join("sub"),
            },
        ));
        assert!(err.contains("unsaved changes"), "{err}");
        // The same Project is simply current, kept as it is.
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::None);
        assert!(
            project_info(&handled)
                .note
                .as_deref()
                .unwrap()
                .contains("unsaved")
        );
        assert_eq!(s(&mut session).project().datasets.len(), 1);

        // Saved, then changed on disk by another writer: opening it again reloads it.
        dispatch(&mut session, Request::Save);
        let mut theirs = on_disk(&folder);
        theirs.add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::Loaded);
        let info = project_info(&handled);
        assert!(info.note.as_deref().unwrap().contains("reloaded"));
        assert_eq!(info.state.datasets.len(), 2);
        assert!(!info.state.can_undo && !info.unsaved);
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::None);
        assert!(
            project_info(&handled)
                .note
                .as_deref()
                .unwrap()
                .contains("already open")
        );

        // Clean: another Project opens; a new one over an existing folder points to open_project.
        let handled = dispatch(&mut session, Request::OpenProject { folder: other });
        assert_eq!(handled.change, Change::Loaded);
        let err = error(dispatch(
            &mut session,
            Request::NewProject {
                image: plot(dir.path()),
                parent: dir.path().to_path_buf(),
            },
        ));
        assert!(
            err.contains("already exists") && err.contains("open_project"),
            "{err}"
        );
    }

    #[test]
    fn queries_and_auto_trace_read_the_windows_image_and_export_writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        match dispatch(&mut session, Request::View(ViewRequest::default())).reply {
            Reply::View(view) => {
                assert_eq!(&view.png[1..4], b"PNG");
                assert_eq!((view.info.width, view.info.height), (120, 80));
            }
            other => panic!("{other:?}"),
        }
        let region = CropRegion::new(500.0, 500.0, 10.0, 10.0).unwrap();
        let err = error(dispatch(
            &mut session,
            Request::View(ViewRequest {
                region: Some(region),
                ..ViewRequest::default()
            }),
        ));
        assert!(err.contains("outside"), "{err}");
        match dispatch(&mut session, Request::ImageColours { region: None }).reply {
            Reply::Colours(colours) => assert_eq!(colours.first(), Some(&RED)),
            other => panic!("{other:?}"),
        }
        match dispatch(&mut session, Request::DetectAxes { region: None }).reply {
            Reply::Axes(axes) => assert!(axes.x_axis.is_none()),
            other => panic!("{other:?}"),
        }

        dispatch(&mut session, add("blob"));
        let handled = dispatch(
            &mut session,
            apply_op(Operation::AutoTrace {
                dataset: "blob".into(),
                kind: TraceKind::Markers,
                n: None,
                metric: None,
                tolerance: None,
                replace: false,
            }),
        );
        match handled.reply {
            Reply::Outcome(o) => assert_eq!(o.new_points, [0]),
            other => panic!("{other:?}"),
        }

        assert!(error(dispatch(&mut session, Request::Export)).contains("cannot export"));
        let p = |px, py, value| CalibrationPoint { px, py, value };
        dispatch(
            &mut session,
            apply_op(Operation::SetCalibration {
                x1: p(0.0, 80.0, 0.0),
                x2: p(120.0, 80.0, 12.0),
                y1: p(0.0, 80.0, 0.0),
                y2: p(0.0, 0.0, 8.0),
                x_scale: None,
                y_scale: None,
                rotation_correction: None,
            }),
        );
        let handled = dispatch(&mut session, Request::Export);
        assert!(handled.status.unwrap().contains("exported"));
        match handled.reply {
            Reply::Exported(e) => {
                assert!(e.export.is_absolute() && e.export.is_file() && e.overlay.is_file());
                assert!(e.digitise_command.starts_with("literarthur digitise"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// Live mode end to end, without a window: the Remote executor of `digiplot-mcp` against an
    /// in-process Control port whose requests run through [`dispatch`].
    #[test]
    fn the_remote_executor_drives_the_dispatcher_over_the_control_port() {
        let dir = tempfile::tempdir().unwrap();
        let image = plot(dir.path());
        let shared: Arc<Mutex<Option<Session>>> = Arc::new(Mutex::new(None));
        let window = Arc::clone(&shared);
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener, move |request| {
            dispatch(&mut window.lock().unwrap(), request).reply
        });

        let mut remote = Remote::new(port);
        assert!(remote.state().unwrap_err().contains("no Project open"));
        let info = remote.new_project(&image, dir.path()).unwrap();
        assert!(info.folder.is_absolute() && info.folder.ends_with("fig.digiplot"));
        let folder = info.folder;
        let o = remote
            .apply(Operation::AddDataset {
                name: "OH".into(),
                colour: Some(ColourSpec::Hex("#e6194b".into())),
            })
            .unwrap();
        assert_eq!(o.dataset, Some(0));
        let o = remote
            .apply(Operation::AutoTrace {
                dataset: 0.into(),
                kind: TraceKind::Markers,
                n: None,
                metric: None,
                tolerance: None,
                replace: false,
            })
            .unwrap();
        assert_eq!(o.new_points, [0]);
        assert!(remote.state().unwrap().unsaved);
        let view = remote
            .view(ViewRequest {
                zoom: Some(2.0),
                ..ViewRequest::default()
            })
            .unwrap();
        assert_eq!(&view.png[1..4], b"PNG");
        assert_eq!(view.info.output_width, 240);
        assert!(remote.detect_axes(None).unwrap().x_axis.is_none());
        assert_eq!(remote.image_colours(None).unwrap().first(), Some(&RED));

        // The user presses Ctrl+Z in the window: the agent's last step is gone.
        assert!(shared.lock().unwrap().as_mut().unwrap().history.undo());
        let state = remote.state().unwrap().state;
        assert!(state.datasets[0].points.is_empty() && state.can_redo);
        remote.redo().unwrap();

        let saved = remote.save().unwrap();
        assert_eq!(saved.folder, folder);
        assert!(!remote.state().unwrap().unsaved);
        assert_eq!(on_disk(&folder).datasets[0].points.len(), 1);
        let step = remote.undo().unwrap();
        assert!(step.message.contains("not saved yet"), "{}", step.message);
        assert!(remote.export().unwrap_err().contains("cannot export"));
        let err = remote
            .open_project(&dir.path().join("nowhere.digiplot"))
            .unwrap_err();
        assert!(err.contains("unsaved changes"), "{err}");
    }

    fn parse(args: &[&str]) -> Result<CommandLine, String> {
        parse_command_line(args.iter().map(OsString::from))
    }

    fn line(folder: Option<&str>, control: Option<u16>) -> Result<CommandLine, String> {
        Ok(CommandLine {
            folder: folder.map(PathBuf::from),
            control,
        })
    }

    #[test]
    fn command_line_takes_a_folder_and_an_optional_control_port() {
        assert_eq!(parse(&[]), line(None, None));
        assert_eq!(parse(&["fig.digiplot"]), line(Some("fig.digiplot"), None));
        assert_eq!(parse(&["--control", "7995"]), line(None, Some(7995)));
        assert_eq!(parse(&["--control=8000"]), line(None, Some(8000)));
        assert_eq!(parse(&["--control"]), line(None, Some(DEFAULT_PORT)));
        assert_eq!(
            parse(&["--control", "fig.digiplot"]),
            line(Some("fig.digiplot"), Some(DEFAULT_PORT))
        );
        assert_eq!(
            parse(&["fig.digiplot", "--control", "7995"]),
            line(Some("fig.digiplot"), Some(7995))
        );
        for bad in [
            &["--control", "0"][..],
            &["--control", "70000"],
            &["--control=x"],
        ] {
            let err = parse(bad).unwrap_err();
            assert!(err.contains("1 to 65535"), "{bad:?}: {err}");
        }
        assert!(parse(&["--port"]).unwrap_err().contains("usage"));
        assert!(
            parse(&["a.digiplot", "b.digiplot"])
                .unwrap_err()
                .contains("only one")
        );
    }
}
