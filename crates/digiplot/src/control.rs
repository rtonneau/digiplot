//! The window's side of the Control port (ADR 0005, Live mode): what a request from
//! `digiplot-mcp --connect <port>` does to the open Project, and the `--control` command line.
//!
//! [`dispatch`] is Slint-free, so it is unit-tested without a window. `main.rs` binds the port,
//! and its listener thread hands each request to the UI thread (`slint::invoke_from_event_loop`),
//! which runs [`dispatch`] on the window's tabs, follows the [`Change`], refreshes the window and
//! sends the reply back. A request acts on the Project of the tab it names (`project`, a Project
//! folder), else on the active tab's (an empty tab, the Start page, has none), and, when it works
//! on one Figure, on the Figure it names (`figure`, an index or a slug), else on the Figure the tab
//! shows. A named Figure is acted on without being shown: the tab keeps showing the Figure it
//! showed, whatever the request. A request on a
//! background tab goes to that tab's History without showing it; a folder no tab holds is an error
//! that lists the open tabs. A change goes through the tab's History exactly as a user's edit: one
//! undo step that Ctrl+Z takes back (once the tab is shown), and the Project is unsaved until the
//! agent's `save` or the user's Save. Opening a Project is opening a tab, as the user's Open does:
//! it fills the active tab when that is empty, else a new tab, and a Project that is open already
//! just becomes the active tab, so no unsaved work is ever replaced. Nothing here writes over a
//! Project file changed on disk: such a request is refused with a message for the agent.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use digiplot_core::control::{
    DEFAULT_PORT, Exported, ExportedAll, ExportedCsv, Hello, ProjectInfo, Reply, Request, Saved,
    Step, TabInfo, View, add_figure_from_file, unknown_project,
};
use digiplot_core::{
    CsvLayout, FigureInfo, FigureRef, IoError, Operation, Project, ProjectFile, RgbaImage,
    apply_with_image, detect_axes, image_colours, resolve_figure,
};

use crate::tabs::{Session, Tabs, absolute};

/// What a request changed, for the window to follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing in the Project: a query, a save or an export, a refused or no-op request.
    None,
    /// One History step (an Operation, an undo or a redo) of the tab with this id, which may be a
    /// background tab, and which parts it touched.
    Edited {
        tab: u64,
        crop: bool,
        calibration: bool,
    },
    /// One History step on a Figure the tab does not show (a request named another one with
    /// `figure`, or added one) of the tab with this id, which may be a background tab: the Project
    /// changed (its unsaved mark, the Project panel) but not what the tab shows, so the window
    /// refreshes and keeps its view, selection and Calibration run as they were.
    OtherFigure { tab: u64 },
    /// An undo or a redo of the tab with this id changed another Figure than the one it showed
    /// (or removed that one): the tab shows that Figure now, as when the user picks it.
    FigureSwitched { tab: u64 },
    /// Another tab is the active one now (a Project that was open already): show it as the user
    /// does when switching to it.
    Switched,
    /// A Project was opened into the active tab (a new tab, the empty one, or the one reloaded):
    /// show its image and start afresh, as after Open.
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

const NO_PROJECT: &str = "the digiplot window has no Project open in its active tab: call \
    open_project with a Project folder or new_project with an image (or ask the user to open one), \
    or name an open tab with `project` (list_tabs shows them)";

/// Run one request on the window's tabs: on the Project of the tab it names, else of the active
/// tab (an error when that is empty), or, for opening a Project, on the list of tabs.
pub fn dispatch(tabs: &mut Tabs, request: Request) -> Handled {
    match request {
        Request::Hello => Handled::reply(Reply::Hello(Hello::this())),
        Request::OpenProject { folder } => open_project(tabs, &folder),
        Request::NewProject { image, parent } => new_project(tabs, &image, &parent),
        Request::ListTabs => Handled::reply(Reply::Tabs(list_tabs(tabs))),
        Request::State { project, figure } => {
            with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
                Handled::reply(project_reply(s, index, None))
            })
        }
        Request::ListFigures { project } => with(tabs, project.as_deref(), |s, _| {
            let figures = FigureInfo::list(s.project(), Some(s.active_figure));
            Handled::reply(Reply::Figures(figures))
        }),
        Request::AddFigure {
            image,
            name,
            project,
        } => with(tabs, project.as_deref(), |s, at| {
            add_figure(s, at, &image, name.as_deref())
        }),
        Request::Apply {
            op,
            project,
            figure,
        } => with_figure(tabs, project.as_deref(), figure.as_ref(), |s, at, index| {
            apply(s, at, index, op)
        }),
        Request::View(request) => {
            let (project, figure) = (request.project.clone(), request.figure.clone());
            with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
                let figure = &s.project().figures[index];
                match with_image(s, index, |image| View::render(figure, image, request)) {
                    Ok(Ok(view)) => Handled::reply(Reply::View(view)),
                    Ok(Err(e)) | Err(e) => Handled::error(e),
                }
            })
        }
        Request::DetectAxes {
            region,
            project,
            figure,
        } => with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
            let region = region.or(s.project().figures[index].crop);
            match with_image(s, index, |image| detect_axes(image, region)) {
                Ok(axes) => Handled::reply(Reply::Axes(axes)),
                Err(e) => Handled::error(e),
            }
        }),
        Request::ImageColours {
            region,
            project,
            figure,
        } => with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
            let region = region.or(s.project().figures[index].crop);
            match with_image(s, index, |image| image_colours(image, region)) {
                Ok(colours) => Handled::reply(Reply::Colours(colours)),
                Err(e) => Handled::error(e),
            }
        }),
        Request::Undo { project } => with(tabs, project.as_deref(), |s, at| step(s, at, true)),
        Request::Redo { project } => with(tabs, project.as_deref(), |s, at| step(s, at, false)),
        Request::Save { project } => with(tabs, project.as_deref(), |s, _| save(s)),
        Request::Export { project, figure } => {
            with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
                export(s, index)
            })
        }
        Request::ExportCsv {
            layout,
            project,
            figure,
        } => with_figure(tabs, project.as_deref(), figure.as_ref(), |s, _, index| {
            export_csv(s, index, layout)
        }),
        Request::ExportAll {
            folder,
            layout,
            project,
        } => with(tabs, project.as_deref(), |s, _| {
            export_all(s, &folder, layout)
        }),
    }
}

/// The tab a request acts on.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// The tab's id, which stays the same when other tabs close.
    id: u64,
    /// It is the tab the user is on: only then does the window need to follow what was done.
    active: bool,
}

/// Run `f` on the Project of the tab holding the folder `project`, else of the active tab.
fn with(
    tabs: &mut Tabs,
    project: Option<&Path>,
    f: impl FnOnce(&mut Session, Place) -> Handled,
) -> Handled {
    let index = match project {
        None => tabs.active_index(),
        Some(folder) => match tabs.find(folder) {
            Some(index) => index,
            None => return Handled::error(unknown_project(&absolute(folder), &list_tabs(tabs))),
        },
    };
    let active = index == tabs.active_index();
    let Some(tab) = tabs.get_mut(index) else {
        return Handled::error(NO_PROJECT);
    };
    let id = tab.id;
    match tab.session.as_mut() {
        Some(s) => f(s, Place { id, active }),
        None => Handled::error(NO_PROJECT),
    }
}

/// Like [`with`], on Figure `index` of the Project: the one `figure` names, else the one the tab
/// shows. A Figure the Project does not have is an error that lists the Figures.
fn with_figure(
    tabs: &mut Tabs,
    project: Option<&Path>,
    figure: Option<&FigureRef>,
    f: impl FnOnce(&mut Session, Place, usize) -> Handled,
) -> Handled {
    with(tabs, project, |s, at| {
        match resolve_figure(s.project(), figure, Some(s.active_figure)) {
            Ok(index) => f(s, at, index),
            Err(e) => Handled::error(e),
        }
    })
}

/// Run `f` on the image of Figure `index`: the one the tab holds when it shows that Figure, else
/// one read for the request (see [`Session::image_of`]; the tab is not changed).
fn with_image<R>(s: &Session, index: usize, f: impl FnOnce(&RgbaImage) -> R) -> Result<R, String> {
    if s.shows_figure(index) {
        return Ok(f(&s.image));
    }
    Ok(f(&s.image_of(index)?))
}

/// The tabs that hold a Project, in tab order (the Start page has nothing to act on).
fn list_tabs(tabs: &Tabs) -> Vec<TabInfo> {
    let active = tabs.active_index();
    tabs.iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let s = t.session.as_ref()?;
            Some(TabInfo {
                folder: absolute(s.folder()),
                name: s.project().name.clone(),
                active: i == active,
                dirty: s.is_dirty(),
            })
        })
        .collect()
}

/// How a status line says an agent act on a Project: with the undo hint when the user is on its
/// tab, with the tab's name when it is in the background (Ctrl+Z acts on the tab shown).
fn agent_status(s: &Session, at: Place, what: &str) -> String {
    if at.active {
        format!("Agent: {what}. Ctrl+Z undoes it.")
    } else {
        format!(
            "Agent: {what}, in the background tab {}. Ctrl+Z undoes it once you show that tab.",
            s.project().name
        )
    }
}

/// The reply that describes the Figure at `index`: the one the tab shows, or the one a request
/// named.
fn project_reply(s: &Session, index: usize, note: Option<String>) -> Reply {
    match ProjectInfo::new(&absolute(s.folder()), &s.history, index) {
        Ok(info) => Reply::Project(Box::new(ProjectInfo {
            unsaved: s.is_dirty(),
            note,
            ..info
        })),
        Err(e) => Reply::Error(e.to_string()),
    }
}

/// Apply `op` to the Figure at `index` as one undo step. When that is not the Figure the tab
/// shows, the change is not followed on screen (the view, selection and Calibration run belong to
/// the Figure shown) and the tab keeps showing what it showed.
fn apply(s: &mut Session, at: Place, index: usize, op: Operation) -> Handled {
    let shown = index == s.active_figure;
    let (crop, calibration) = {
        let figure = &s.project().figures[index];
        (figure.crop, figure.calibration.clone())
    };
    // The image of a Figure that is not the shown one is read for this request only.
    let other = if s.shows_figure(index) {
        None
    } else {
        match s.image_of(index) {
            Ok(image) => Some(image),
            Err(e) => return Handled::error(e),
        }
    };
    let (_, editor) = s.parts();
    let image = other.as_ref().unwrap_or(&editor.image);
    match apply_with_image(&mut editor.history, index, op, Some(image)) {
        Ok(outcome) if outcome.changed => {
            let figure = &s.project().figures[index];
            let what = if shown {
                outcome.message.clone()
            } else {
                format!("{} (Figure {})", outcome.message, figure.slug)
            };
            let change = if shown {
                Change::Edited {
                    tab: at.id,
                    crop: figure.crop != crop,
                    calibration: figure.calibration != calibration,
                }
            } else {
                Change::OtherFigure { tab: at.id }
            };
            Handled {
                change,
                status: Some(agent_status(s, at, &what)),
                reply: Reply::Outcome(outcome),
            }
        }
        Ok(outcome) => Handled::reply(Reply::Outcome(outcome)),
        Err(e) => Handled::error(e.to_string()),
    }
}

/// Add a Figure from an image file as one undo step; the tab keeps showing the Figure it showed.
fn add_figure(s: &mut Session, at: Place, image: &Path, name: Option<&str>) -> Handled {
    let active = Some(s.active_figure);
    let (file, editor) = s.parts();
    match add_figure_from_file(file, &mut editor.history, image, name, active) {
        Ok(added) => Handled {
            change: Change::OtherFigure { tab: at.id },
            status: Some(agent_status(s, at, &added.message)),
            reply: Reply::FigureAdded(Box::new(added)),
        },
        Err(e) => Handled::error(e),
    }
}

/// Undo (`back`) or redo one step of the tab's History, whoever made it.
fn step(s: &mut Session, at: Place, back: bool) -> Handled {
    let (crop, calibration) = (s.figure().crop, s.figure().calibration.clone());
    let figures_before = s.project().figures.len();
    let report = if back {
        s.history.undo_step()
    } else {
        s.history.redo_step()
    };
    let Some(report) = report else {
        return Handled::error(if back {
            "nothing to undo"
        } else {
            "nothing to redo"
        });
    };
    // A step may have added or removed a Figure, or changed another one: the tab follows it.
    let resynced = s.follow_step(report, figures_before);
    let what = if back {
        "undid the last change in the window, as Ctrl+Z does"
    } else {
        "redid the last undone change in the window, as Ctrl+Y does"
    };
    let saved = if s.is_dirty() {
        "not saved yet: call save, or the user saves"
    } else {
        "the window now matches the saved Project files"
    };
    Handled {
        reply: Reply::Step(Step {
            message: format!("{what}; {saved}"),
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
        }),
        change: if resynced.changed {
            Change::FigureSwitched { tab: at.id }
        } else {
            Change::Edited {
                tab: at.id,
                crop: s.figure().crop != crop,
                calibration: s.figure().calibration != calibration,
            }
        },
        status: Some(format!(
            "{}{}",
            match (back, at.active) {
                (true, true) => "Agent: undone. Ctrl+Y redoes it.".to_string(),
                (false, true) => "Agent: redone. Ctrl+Z undoes it.".to_string(),
                (back, false) => format!(
                    "Agent: {} in the background tab {}.",
                    if back { "undone" } else { "redone" },
                    s.project().name
                ),
            },
            resynced
                .error
                .map(|e| format!(" Cannot show that Figure: {e}"))
                .unwrap_or_default()
        )),
    }
}

/// The agent's save: through the two-writer guard, never over a file changed on disk (only the
/// user may agree to that, in the window's own Save).
fn save(s: &mut Session) -> Handled {
    let folder = absolute(s.folder());
    let project = s.project().clone();
    match s.save() {
        Ok(()) => {
            Handled {
                reply: Reply::Saved(Saved {
                    message: "Project files saved (project.json and each figure.json), as the user's Save does"
                        .into(),
                    folder: folder.clone(),
                }),
                change: Change::None,
                status: Some(format!("Agent saved {}.", folder.display())),
            }
        }
        Err(IoError::ChangedOnDisk(_)) if project != s.saved => Handled::error(format!(
            "refused: the Project files in `{}` (project.json or a figure.json) changed on disk \
             since the window opened or last saved them (another program wrote them, perhaps \
             digiplot-mcp in Headless mode). Nothing was saved, and the window keeps its unsaved \
             changes. Ask the user which version to keep: saving from the window asks them \
             whether to overwrite the files.",
            folder.display()
        )),
        Err(IoError::ChangedOnDisk(_)) => Handled::error(format!(
            "refused: the Project files in `{}` (project.json or a figure.json) changed on disk \
             since the window opened or last saved them (another program wrote them, perhaps \
             digiplot-mcp in Headless mode), and the window has no unsaved changes. Nothing was \
             saved. Call open_project on the same folder to reload the newer files into the \
             window.",
            folder.display()
        )),
        Err(e) => Handled::error(format!(
            "could not save the Project files in `{}`: {e}",
            folder.display()
        )),
    }
}

/// The folder of the Figure at `index`, absolute.
fn figure_folder(s: &Session, index: usize) -> PathBuf {
    absolute(&s.file.figure_folder(&s.project().figures[index]))
}

fn export(s: &Session, index: usize) -> Handled {
    match Exported::write(&s.project().figures[index], &figure_folder(s, index)) {
        Ok(exported) => Handled {
            status: Some(format!("Agent exported {}.", exported.export.display())),
            reply: Reply::Exported(exported),
            change: Change::None,
        },
        Err(e) => Handled::error(e),
    }
}

fn export_csv(s: &Session, index: usize, layout: CsvLayout) -> Handled {
    match ExportedCsv::write(
        &s.project().figures[index],
        &figure_folder(s, index),
        layout,
    ) {
        Ok(exported) => Handled {
            status: Some(format!("Agent wrote {}.", exported.csv.display())),
            reply: Reply::CsvExported(exported),
            change: Change::None,
        },
        Err(e) => Handled::error(e),
    }
}

/// Export every calibrated Figure with Points of the window's Project, unsaved changes included.
fn export_all(s: &Session, folder: &Path, layout: CsvLayout) -> Handled {
    match ExportedAll::write(
        s.project(),
        &absolute(s.folder()),
        &absolute(folder),
        layout,
    ) {
        Ok(exported) => Handled {
            status: Some(format!(
                "Agent exported {} files to {}.",
                exported.written.len(),
                exported.folder.display()
            )),
            reply: Reply::AllExported(exported),
            change: Change::None,
        },
        Err(e) => Handled::error(e),
    }
}

/// Open a Project folder as the user's Open does (see the module docs). A Project that is open
/// already is not read again, unless its files changed on disk since and the tab has no
/// unsaved changes: then the tab is reloaded as it is on disk, its undo history dropped.
fn open_project(tabs: &mut Tabs, folder: &Path) -> Handled {
    let mut note = None;
    let mut reload = None;
    if let Some(index) = tabs.find(folder) {
        let Some(s) = tabs.get(index).and_then(|t| t.session.as_ref()) else {
            return Handled::error("the tab of this Project has no Project");
        };
        let changed = match s.file.changed_on_disk() {
            Ok(changed) => changed,
            Err(e) => return Handled::error(e.to_string()),
        };
        let kept = match (s.is_dirty(), changed) {
            (false, false) => Some(
                "this Project is already open in the window: nothing reloaded, its undo history \
                 kept",
            ),
            (true, false) => Some(
                "this Project is already open in the window, with unsaved changes: nothing \
                 reloaded",
            ),
            (true, true) => Some(
                "this Project is already open in the window, with unsaved changes, and \
                 its files also changed on disk since (another writer): the window keeps \
                 its version; the save tool is refused, and the user's Save asks before \
                 overwriting",
            ),
            (false, true) => None,
        };
        if let Some(kept) = kept {
            let reply = project_reply(s, s.active_figure, Some(kept.into()));
            let name = s.project().name.clone();
            let switched = tabs.activate(index);
            return Handled {
                reply,
                change: if switched {
                    Change::Switched
                } else {
                    Change::None
                },
                status: switched.then(|| format!("Agent switched to {name}.")),
            };
        }
        note = Some(
            "the Project files had changed on disk: reloaded as they are now; the window's undo \
             history of it is dropped"
                .to_string(),
        );
        reload = Some(index);
    }
    match ProjectFile::open(folder) {
        Ok((file, project)) => load(tabs, reload, file, project, "Agent opened", note),
        Err(e) => Handled::error(format!("cannot open `{}`: {e}", folder.display())),
    }
}

fn new_project(tabs: &mut Tabs, image: &Path, parent: &Path) -> Handled {
    match ProjectFile::create(image, parent) {
        Ok((file, project)) => load(tabs, None, file, project, "Agent created", None),
        Err(IoError::FolderExists(folder)) => Handled::error(format!(
            "`{}` already exists: open it with open_project, or create the new Project in another \
             parent folder",
            folder.display()
        )),
        Err(e) => Handled::error(e.to_string()),
    }
}

/// Put a Project in a tab, which becomes the active one: tab `reload` (reloaded from disk), else
/// the active tab if it is empty, else a new tab.
fn load(
    tabs: &mut Tabs,
    reload: Option<usize>,
    file: ProjectFile,
    project: Project,
    verb: &str,
    note: Option<String>,
) -> Handled {
    let folder = file.folder().to_path_buf();
    match Session::new(file, project) {
        Ok(session) => {
            match reload {
                Some(index) => tabs.reopen(index, session),
                None => {
                    tabs.open(session);
                }
            }
            match tabs.session() {
                Some(s) => Handled {
                    reply: project_reply(s, s.active_figure, note),
                    change: Change::Loaded,
                    status: Some(format!("{verb} {}.", folder.display())),
                },
                None => Handled::error("the opened Project is not in the active tab"),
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

    use digiplot_core::control::{Remote, TabInfo, ViewRequest, bind, serve};
    use digiplot_core::{
        CalibrationPoint, ColourSpec, CropRegion, CsvLayout, FigureRef, RgbaImage, TraceKind,
    };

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

    /// A window with a new Project made from [`plot`] in `dir`, in its one tab.
    fn window(dir: &Path) -> Tabs {
        let mut tabs = Tabs::new();
        let handled = dispatch(
            &mut tabs,
            Request::NewProject {
                image: plot(dir),
                parent: dir.to_path_buf(),
            },
        );
        assert_eq!(handled.change, Change::Loaded, "{:?}", handled.reply);
        assert_eq!(tabs.len(), 1, "the empty tab was filled");
        tabs
    }

    fn apply_op(op: Operation) -> Request {
        Request::Apply {
            op,
            project: None,
            figure: None,
        }
    }

    /// The change of an edit of the active tab.
    fn edited(tabs: &Tabs, crop: bool, calibration: bool) -> Change {
        Change::Edited {
            tab: tabs.active().id,
            crop,
            calibration,
        }
    }

    fn state() -> Request {
        Request::State {
            project: None,
            figure: None,
        }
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

    fn s(tabs: &mut Tabs) -> &mut Session {
        tabs.session_mut().expect("a Project is open")
    }

    fn on_disk(folder: &Path) -> Project {
        Project::open(folder).unwrap()
    }

    #[test]
    fn without_a_project_requests_say_how_to_open_one_and_hello_answers() {
        let mut none = Tabs::new();
        let err = error(dispatch(&mut none, state()));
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
        assert_eq!(handled.change, edited(&session, false, false));
        assert!(handled.status.unwrap().contains("Ctrl+Z"));
        match handled.reply {
            Reply::Outcome(o) => assert!(o.changed && o.dataset == Some(0)),
            other => panic!("{other:?}"),
        }
        assert!(
            s(&mut session).is_dirty(),
            "the window's title gets its `*`"
        );
        let state = dispatch(&mut session, state());
        assert!(project_info(&state).unsaved);
        // Nothing written yet: the agent's edit is saved like a user's, by Save.
        assert!(
            on_disk(s(&mut session).folder()).figures[0]
                .datasets
                .is_empty()
        );

        // Ctrl+Z in the window (App::history_step) takes it back in one step.
        let s0 = s(&mut session);
        assert!(s0.history.undo());
        assert!(s0.figure().datasets.is_empty());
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
        assert_eq!(handled.change, edited(&session, true, false));
        let handled = dispatch(
            &mut session,
            apply_op(Operation::SetAxisScales {
                x_scale: Some(digiplot_core::AxisScale::Log10),
                y_scale: None,
            }),
        );
        assert_eq!(handled.change, edited(&session, false, true));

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
            error(dispatch(&mut session, Request::Undo { project: None })),
            "nothing to undo"
        );
        dispatch(&mut session, add("OH"));
        let handled = dispatch(&mut session, Request::Undo { project: None });
        assert!(matches!(handled.change, Change::Edited { .. }));
        match handled.reply {
            Reply::Step(step) => {
                assert!(!step.can_undo && step.can_redo);
                assert!(
                    step.message.contains("matches the saved Project files"),
                    "{}",
                    step.message
                );
            }
            other => panic!("{other:?}"),
        }
        match dispatch(&mut session, Request::Redo { project: None }).reply {
            Reply::Step(step) => {
                assert!(step.message.contains("not saved yet"), "{}", step.message)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            error(dispatch(&mut session, Request::Redo { project: None })),
            "nothing to redo"
        );
        assert_eq!(s(&mut session).figure().datasets.len(), 1);
    }

    #[test]
    fn an_undo_that_changes_another_figure_or_removes_the_shown_one_moves_the_tab_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = window(dir.path());
        let id = tabs.active().id;
        // A second Figure, as the window's Add Figure makes it, then an edit of the first one.
        let second = dir.path().join("second.png");
        RgbaImage::from_raw(20, 10, vec![9u8; 20 * 10 * 4])
            .unwrap()
            .save(&second)
            .unwrap();
        let session = s(&mut tabs);
        let current = session.project().clone();
        let figure = session
            .file
            .new_figure_from_file(&current, &second)
            .unwrap();
        digiplot_core::add_figure(&mut session.history, figure).unwrap();
        session
            .history
            .edit_figure(0, |f| f.add_dataset("OH").map(|_| ()))
            .unwrap();
        session.set_active_figure(1).unwrap();

        // The edit of Figure 0 is undone: the tab shows Figure 0, and the window is told.
        let handled = dispatch(&mut tabs, Request::Undo { project: None });
        assert_eq!(handled.change, Change::FigureSwitched { tab: id });
        assert_eq!(s(&mut tabs).active_figure, 0);
        assert_eq!(s(&mut tabs).image.dimensions(), (120, 80));
        // Undoing the add while the second Figure is shown leaves the first one, in range.
        s(&mut tabs).set_active_figure(1).unwrap();
        let handled = dispatch(&mut tabs, Request::Undo { project: None });
        assert_eq!(handled.change, Change::FigureSwitched { tab: id });
        assert_eq!(s(&mut tabs).project().figures.len(), 1);
        assert_eq!(s(&mut tabs).active_figure, 0);
        // Redoing the add shows the added Figure, redoing the edit of Figure 0 shows Figure 0.
        let handled = dispatch(&mut tabs, Request::Redo { project: None });
        assert_eq!(handled.change, Change::FigureSwitched { tab: id });
        assert_eq!(s(&mut tabs).active_figure, 1);
        let handled = dispatch(&mut tabs, Request::Redo { project: None });
        assert_eq!(handled.change, Change::FigureSwitched { tab: id });
        assert_eq!(s(&mut tabs).active_figure, 0);
        // A step on the Figure that is shown is an ordinary edit.
        let handled = dispatch(&mut tabs, Request::Undo { project: None });
        assert!(
            matches!(handled.change, Change::Edited { .. }),
            "{:?}",
            handled.change
        );
    }

    #[test]
    fn save_writes_project_json_and_never_over_a_file_changed_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        let folder = s(&mut session).folder().to_path_buf();
        dispatch(&mut session, add("OH"));
        let handled = dispatch(&mut session, Request::Save { project: None });
        assert!(handled.status.is_some());
        match handled.reply {
            Reply::Saved(saved) => assert!(saved.folder.is_absolute()),
            other => panic!("{other:?}"),
        }
        assert!(!s(&mut session).is_dirty());
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 1);

        // Another writer (digiplot-mcp in Headless mode) saves the folder; the window edits on.
        let mut theirs = on_disk(&folder);
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        let bytes = std::fs::read(folder.join("project.json")).unwrap();
        dispatch(&mut session, add("H2O2"));
        let err = error(dispatch(&mut session, Request::Save { project: None }));
        assert!(
            err.contains("changed on disk") && err.contains("overwrite"),
            "{err}"
        );
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
        assert!(s(&mut session).is_dirty(), "the window keeps its changes");

        // A clean window over a file changed on disk is told to reload, not to overwrite.
        dispatch(&mut session, Request::Undo { project: None });
        assert!(!s(&mut session).is_dirty());
        let err = error(dispatch(&mut session, Request::Save { project: None }));
        assert!(
            err.contains("open_project") && !err.contains("overwrite"),
            "{err}"
        );
        assert_eq!(std::fs::read(folder.join("project.json")).unwrap(), bytes);
    }

    #[test]
    fn open_and_new_open_tabs_and_never_replace_a_project_with_unsaved_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        let folder = s(&mut session).folder().to_path_buf();
        let other_dir = tempfile::tempdir().unwrap();
        let other = window(other_dir.path())
            .session()
            .unwrap()
            .folder()
            .to_path_buf();

        // Unsaved changes stay where they are: another Project opens in a new tab, which is the
        // active one, and so does a new one.
        dispatch(&mut session, add("OH"));
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: other.clone(),
            },
        );
        assert_eq!(handled.change, Change::Loaded, "{:?}", handled.reply);
        assert_eq!(
            (session.len(), session.active_index()),
            (2, 1),
            "a new tab, shown"
        );
        assert!(!project_info(&handled).unsaved);
        assert!(
            session.get(0).unwrap().is_dirty(),
            "the first tab is untouched"
        );
        let third_dir = tempfile::tempdir().unwrap();
        let handled = dispatch(
            &mut session,
            Request::NewProject {
                image: plot(third_dir.path()),
                parent: third_dir.path().join("sub"),
            },
        );
        assert_eq!(handled.change, Change::Loaded, "{:?}", handled.reply);
        assert_eq!((session.len(), session.active_index()), (3, 2));

        // The same Project is simply switched to, kept as it is.
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::Switched);
        assert_eq!((session.len(), session.active_index()), (3, 0));
        assert!(handled.status.as_deref().unwrap().contains("switched"));
        assert!(
            project_info(&handled)
                .note
                .as_deref()
                .unwrap()
                .contains("unsaved")
        );
        assert_eq!(s(&mut session).figure().datasets.len(), 1);
        // Already the active tab: nothing to show.
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::None);

        // Saved, then changed on disk by another writer: opening it again reloads that tab.
        dispatch(&mut session, Request::Save { project: None });
        let mut theirs = on_disk(&folder);
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        let handled = dispatch(
            &mut session,
            Request::OpenProject {
                folder: folder.clone(),
            },
        );
        assert_eq!(handled.change, Change::Loaded);
        assert_eq!((session.len(), session.active_index()), (3, 0), "same tab");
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

        // Another open Project: its tab is shown. A new one over an existing folder points to
        // open_project.
        let handled = dispatch(&mut session, Request::OpenProject { folder: other });
        assert_eq!(handled.change, Change::Switched);
        assert_eq!(session.active_index(), 1);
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
        assert_eq!(session.len(), 3);
    }

    #[test]
    fn requests_act_on_the_active_tab_and_an_empty_tab_has_no_project() {
        let dir = tempfile::tempdir().unwrap();
        let other_dir = tempfile::tempdir().unwrap();
        let mut tabs = window(dir.path());
        dispatch(
            &mut tabs,
            Request::NewProject {
                image: plot(other_dir.path()),
                parent: other_dir.path().to_path_buf(),
            },
        );
        assert_eq!((tabs.len(), tabs.active_index()), (2, 1));

        // The Operation lands in the active tab only; the other tab is not even dirty.
        dispatch(&mut tabs, add("OH"));
        assert!(tabs.get(1).unwrap().is_dirty() && !tabs.get(0).unwrap().is_dirty());
        // The user shows the first tab: requests follow.
        assert!(tabs.activate(0));
        match dispatch(&mut tabs, state()).reply {
            Reply::Project(info) => assert!(info.state.datasets.is_empty() && !info.unsaved),
            other => panic!("{other:?}"),
        }
        dispatch(&mut tabs, add("H2O2"));
        assert_eq!(s(&mut tabs).figure().datasets[0].name, "H2O2");
        assert_eq!(
            tabs.get(1)
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .figure()
                .datasets[0]
                .name,
            "OH"
        );
        let handled = dispatch(&mut tabs, Request::Undo { project: None });
        assert!(matches!(handled.reply, Reply::Step(_)));
        assert!(
            tabs.get(1).unwrap().is_dirty(),
            "the other tab's History is its own"
        );

        // The user presses `+`: the Start page has no Project to act on ...
        tabs.new_tab();
        let err = error(dispatch(&mut tabs, add("OH")));
        assert!(
            err.contains("no Project open") && err.contains("active tab"),
            "{err}"
        );
        assert!(
            error(dispatch(&mut tabs, Request::Save { project: None })).contains("no Project open")
        );
        // ... and opening a Project fills it, as it does for the user.
        let folder = tabs.get(0).unwrap().folder().unwrap().to_path_buf();
        let handled = dispatch(&mut tabs, Request::OpenProject { folder });
        assert_eq!(
            handled.change,
            Change::Switched,
            "it is open already: its tab is shown"
        );
        assert_eq!(tabs.active_index(), 0);
        assert!(tabs.activate(2), "the empty tab");
        let third = tempfile::tempdir().unwrap();
        let handled = dispatch(
            &mut tabs,
            Request::NewProject {
                image: plot(third.path()),
                parent: third.path().to_path_buf(),
            },
        );
        assert_eq!(handled.change, Change::Loaded);
        assert_eq!(
            (tabs.len(), tabs.active_index()),
            (3, 2),
            "the empty tab was filled"
        );
    }

    /// Two tabs, the second (index 1) active; returns their Project folders.
    fn two_tabs(first: &Path, second: &Path) -> (Tabs, PathBuf, PathBuf) {
        let mut tabs = window(first);
        let a = s(&mut tabs).folder().to_path_buf();
        let handled = dispatch(
            &mut tabs,
            Request::NewProject {
                image: plot(second),
                parent: second.to_path_buf(),
            },
        );
        assert_eq!(handled.change, Change::Loaded, "{:?}", handled.reply);
        let b = s(&mut tabs).folder().to_path_buf();
        assert_eq!((tabs.len(), tabs.active_index()), (2, 1));
        (tabs, a, b)
    }

    fn named(project: &Path, request: fn(Option<PathBuf>) -> Request) -> Request {
        request(Some(project.to_path_buf()))
    }

    fn tab_list(tabs: &mut Tabs) -> Vec<TabInfo> {
        match dispatch(tabs, Request::ListTabs).reply {
            Reply::Tabs(list) => list,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn list_tabs_gives_folder_name_active_and_dirty_and_skips_the_start_page() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut tabs, a, b) = two_tabs(d1.path(), d2.path());
        dispatch(&mut tabs, add("OH"));
        tabs.new_tab();
        let list = tab_list(&mut tabs);
        assert_eq!(list.len(), 2, "the Start page is not listed");
        assert_eq!(list[0].folder, absolute(&a));
        assert_eq!(list[1].folder, absolute(&b));
        assert_eq!(
            (list[0].name.as_str(), list[1].name.as_str()),
            ("fig", "fig")
        );
        assert!(
            !list[0].dirty && list[1].dirty,
            "only the tab the agent edited"
        );
        assert!(
            !list[0].active && !list[1].active,
            "the user is on the Start page"
        );
        assert!(tabs.activate(0));
        let list = tab_list(&mut tabs);
        assert!(list[0].active && !list[1].active);
        // A window with only the Start page has none.
        assert!(tab_list(&mut Tabs::new()).is_empty());
    }

    #[test]
    fn a_request_on_a_background_tab_edits_its_history_without_switching_tabs() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut tabs, a, b) = two_tabs(d1.path(), d2.path());
        let first_id = tabs.get(0).unwrap().id;

        // The user is on tab 1; the agent edits tab 0.
        let handled = dispatch(
            &mut tabs,
            Request::Apply {
                op: Operation::AddDataset {
                    name: "OH".into(),
                    colour: Some(ColourSpec::Rgb(RED)),
                },
                project: Some(a.clone()),
                figure: None,
            },
        );
        assert_eq!(
            handled.change,
            Change::Edited {
                tab: first_id,
                crop: false,
                calibration: false
            },
            "{:?}",
            handled.reply
        );
        let status = handled.status.unwrap();
        assert!(
            status.contains("background tab fig") && status.contains("show that tab"),
            "{status}"
        );
        match handled.reply {
            Reply::Outcome(o) => assert!(o.changed && o.dataset == Some(0)),
            other => panic!("{other:?}"),
        }
        assert_eq!(tabs.active_index(), 1, "no tab switch");
        assert!(tabs.get(0).unwrap().is_dirty() && !tabs.get(1).unwrap().is_dirty());
        assert!(s(&mut tabs).figure().datasets.is_empty());

        // The other requests follow the same Project, and the active tab's are left alone.
        match dispatch(
            &mut tabs,
            named(&a, |project| Request::State {
                project,
                figure: None,
            }),
        )
        .reply
        {
            Reply::Project(info) => {
                assert_eq!(info.folder, absolute(&a));
                assert!(info.unsaved && info.state.datasets.len() == 1);
            }
            other => panic!("{other:?}"),
        }
        match dispatch(&mut tabs, state()).reply {
            Reply::Project(info) => assert!(!info.unsaved && info.state.datasets.is_empty()),
            other => panic!("{other:?}"),
        }
        let view = Request::View(ViewRequest {
            project: Some(a.clone()),
            ..ViewRequest::default()
        });
        assert!(matches!(dispatch(&mut tabs, view).reply, Reply::View(_)));
        assert!(matches!(
            dispatch(
                &mut tabs,
                named(&a, |project| Request::ImageColours {
                    region: None,
                    project,
                    figure: None
                })
            )
            .reply,
            Reply::Colours(_)
        ));
        assert!(matches!(
            dispatch(
                &mut tabs,
                named(&a, |project| Request::DetectAxes {
                    region: None,
                    project,
                    figure: None
                })
            )
            .reply,
            Reply::Axes(_)
        ));

        // Undo and redo take the background tab's own History, and the other's stays as it was.
        let handled = dispatch(&mut tabs, named(&a, |project| Request::Undo { project }));
        assert_eq!(
            handled.change,
            Change::Edited {
                tab: first_id,
                crop: false,
                calibration: false
            }
        );
        assert!(!tabs.get(0).unwrap().is_dirty());
        assert!(handled.status.unwrap().contains("background tab"));
        let handled = dispatch(&mut tabs, named(&a, |project| Request::Redo { project }));
        assert!(matches!(handled.reply, Reply::Step(_)));
        assert_eq!(
            error(dispatch(&mut tabs, Request::Redo { project: None })),
            "nothing to redo",
            "the active tab has nothing to redo"
        );

        // Save and Export act on the named tab's folder too.
        let handled = dispatch(&mut tabs, named(&a, |project| Request::Save { project }));
        match handled.reply {
            Reply::Saved(saved) => assert_eq!(saved.folder, absolute(&a)),
            other => panic!("{other:?}"),
        }
        assert_eq!(on_disk(&a).figures[0].datasets.len(), 1);
        assert!(on_disk(&b).figures[0].datasets.is_empty());
        let err = error(dispatch(
            &mut tabs,
            named(&a, |project| Request::Export {
                project,
                figure: None,
            }),
        ));
        assert!(err.contains("cannot export"), "{err}");

        // The same folder spelled another way is the same tab.
        let spelled = a.join("..").join(a.file_name().unwrap());
        match dispatch(
            &mut tabs,
            Request::State {
                project: Some(spelled),
                figure: None,
            },
        )
        .reply
        {
            Reply::Project(info) => assert_eq!(info.folder, absolute(&a)),
            other => panic!("{other:?}"),
        }
        assert_eq!(tabs.active_index(), 1, "still no switch");
    }

    #[test]
    fn a_calibration_edit_of_a_background_tab_waits_for_the_tab_to_be_shown() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut tabs, a, _) = two_tabs(d1.path(), d2.path());
        let id = tabs.get(0).unwrap().id;
        let handled = dispatch(
            &mut tabs,
            Request::Apply {
                op: Operation::SetCrop {
                    x: 10.0,
                    y: 10.0,
                    width: 80.0,
                    height: 60.0,
                },
                project: Some(a),
                figure: None,
            },
        );
        // The window learns which tab (by id) and that the crop changed: it frames the tab only
        // if it is the shown one.
        assert_eq!(
            handled.change,
            Change::Edited {
                tab: id,
                crop: true,
                calibration: false
            }
        );
        assert!(!tabs.is_active_id(id));
    }

    #[test]
    fn an_unknown_project_is_an_error_that_lists_the_open_tabs_and_changes_nothing() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (mut tabs, a, b) = two_tabs(d1.path(), d2.path());
        dispatch(&mut tabs, add("OH"));
        let nowhere = d1.path().join("nowhere.digiplot");
        let requests = [
            Request::State {
                project: Some(nowhere.clone()),
                figure: None,
            },
            Request::Apply {
                op: Operation::ClearCrop,
                project: Some(nowhere.clone()),
                figure: None,
            },
            Request::View(ViewRequest {
                project: Some(nowhere.clone()),
                ..ViewRequest::default()
            }),
            Request::Undo {
                project: Some(nowhere.clone()),
            },
            Request::Save {
                project: Some(nowhere.clone()),
            },
        ];
        for request in requests {
            let err = error(dispatch(&mut tabs, request));
            assert!(
                err.contains("nowhere.digiplot")
                    && err.contains(&a.display().to_string())
                    && err.contains(&b.display().to_string())
                    && err.contains("active")
                    && err.contains("unsaved")
                    && err.contains("open_project"),
                "{err}"
            );
        }
        assert_eq!(tabs.active_index(), 1);
        assert!(tabs.get(1).unwrap().is_dirty() && !tabs.get(0).unwrap().is_dirty());

        // Naming a Project does not help an empty window: the list is empty.
        let err = error(dispatch(
            &mut Tabs::new(),
            Request::State {
                project: Some(nowhere),
                figure: None,
            },
        ));
        assert!(err.contains("no Project is open"), "{err}");

        // A named Project is found even while the active tab is the Start page, which has no
        // Project of its own to fall back on.
        tabs.new_tab();
        assert!(error(dispatch(&mut tabs, state())).contains("no Project open"));
        match dispatch(
            &mut tabs,
            named(&a, |project| Request::State {
                project,
                figure: None,
            }),
        )
        .reply
        {
            Reply::Project(info) => assert_eq!(info.folder, absolute(&a)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn detect_markers_reads_the_windows_image_through_the_control_port_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = window(dir.path());
        dispatch(&mut session, add("blob"));
        let handled = dispatch(
            &mut session,
            apply_op(Operation::DetectMarkers {
                dataset: "blob".into(),
            }),
        );
        assert!(
            matches!(handled.change, Change::Edited { .. }),
            "{:?}",
            handled.change
        );
        match handled.reply {
            Reply::Outcome(o) => assert!(o.changed, "{o:?}"),
            other => panic!("{other:?}"),
        }
        let state = dispatch(
            &mut session,
            Request::State {
                project: None,
                figure: None,
            },
        );
        let markers = project_info(&state).state.datasets[0]
            .markers
            .clone()
            .expect("a Marker list");
        assert_eq!(markers.detected.len(), 1, "{markers:?}");
        let m = markers.detected[0];
        assert!(
            (m.px - 55.0).abs() < 1.0 && (m.py - 35.0).abs() < 1.0,
            "{m:?}"
        );

        // A box round the block adds a boxed marker only where none is listed.
        let handled = dispatch(
            &mut session,
            apply_op(Operation::AddMarker {
                dataset: "blob".into(),
                x: 45.0,
                y: 25.0,
                width: 20.0,
                height: 20.0,
            }),
        );
        match handled.reply {
            Reply::Outcome(o) => assert_eq!(o.selected_marker, Some(0), "{o:?}"),
            other => panic!("{other:?}"),
        }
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
        match dispatch(
            &mut session,
            Request::ImageColours {
                region: None,
                project: None,
                figure: None,
            },
        )
        .reply
        {
            Reply::Colours(colours) => assert_eq!(colours.first(), Some(&RED)),
            other => panic!("{other:?}"),
        }
        match dispatch(
            &mut session,
            Request::DetectAxes {
                region: None,
                project: None,
                figure: None,
            },
        )
        .reply
        {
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
                sampling: digiplot_core::LineSampling::default(),
                follow_hidden: None,
            }),
        );
        match handled.reply {
            Reply::Outcome(o) => assert_eq!(o.new_points, [0]),
            other => panic!("{other:?}"),
        }

        assert!(
            error(dispatch(
                &mut session,
                Request::Export {
                    project: None,
                    figure: None,
                }
            ))
            .contains("cannot export")
        );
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
        let handled = dispatch(
            &mut session,
            Request::Export {
                project: None,
                figure: None,
            },
        );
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
        let shared: Arc<Mutex<Tabs>> = Arc::new(Mutex::new(Tabs::new()));
        let window = Arc::clone(&shared);
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener, move |request| {
            dispatch(&mut window.lock().unwrap(), request).reply
        });

        let mut remote = Remote::new(port);
        assert!(
            remote
                .state(None, None)
                .unwrap_err()
                .contains("no Project open")
        );
        let info = remote.new_project(&image, dir.path()).unwrap();
        assert!(info.folder.is_absolute() && info.folder.ends_with("fig.digiplot"));
        let folder = info.folder;
        let o = remote
            .apply(
                None,
                None,
                Operation::AddDataset {
                    name: "OH".into(),
                    colour: Some(ColourSpec::Hex("#e6194b".into())),
                },
            )
            .unwrap();
        assert_eq!(o.dataset, Some(0));
        let o = remote
            .apply(
                None,
                None,
                Operation::AutoTrace {
                    dataset: 0.into(),
                    kind: TraceKind::Markers,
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
        assert!(remote.state(None, None).unwrap().unsaved);
        let view = remote
            .view(ViewRequest {
                zoom: Some(2.0),
                ..ViewRequest::default()
            })
            .unwrap();
        assert_eq!(&view.png[1..4], b"PNG");
        assert_eq!(view.info.output_width, 240);
        assert!(
            remote
                .detect_axes(None, None, None)
                .unwrap()
                .x_axis
                .is_none()
        );
        assert_eq!(
            remote.image_colours(None, None, None).unwrap().first(),
            Some(&RED)
        );

        // The user presses Ctrl+Z in the window: the agent's last step is gone.
        assert!(shared.lock().unwrap().session_mut().unwrap().history.undo());
        let state = remote.state(None, None).unwrap().state;
        assert!(state.datasets[0].points.is_empty() && state.can_redo);
        remote.redo(None).unwrap();

        let saved = remote.save(None).unwrap();
        assert_eq!(saved.folder, folder);
        assert!(!remote.state(None, None).unwrap().unsaved);
        assert_eq!(on_disk(&folder).figures[0].datasets[0].points.len(), 1);
        let step = remote.undo(None).unwrap();
        assert!(step.message.contains("not saved yet"), "{}", step.message);
        assert!(
            remote
                .export(None, None)
                .unwrap_err()
                .contains("cannot export")
        );
        let err = remote
            .open_project(&dir.path().join("nowhere.digiplot"))
            .unwrap_err();
        assert!(err.contains("cannot open"), "{err}");
        // A Project with unsaved changes is not in the way of opening another: it opens in a
        // tab of its own.
        let other = tempfile::tempdir().unwrap();
        let info = remote
            .new_project(&plot(other.path()), other.path())
            .unwrap();
        assert!(!info.unsaved);
        assert_eq!(shared.lock().unwrap().len(), 2);

        // list_tabs and `project`: the agent edits the first tab while the second is shown.
        let tabs = remote.list_tabs().unwrap();
        assert_eq!(tabs.len(), 2);
        assert!(!tabs[0].active && tabs[1].active && tabs[0].dirty && !tabs[1].dirty);
        assert_eq!(tabs[0].folder, folder);
        let o = remote
            .apply(
                Some(&folder),
                None,
                Operation::AddDataset {
                    name: "H2O2".into(),
                    colour: None,
                },
            )
            .unwrap();
        assert_eq!(o.dataset, Some(1));
        assert_eq!(shared.lock().unwrap().active_index(), 1, "not switched");
        assert_eq!(
            remote
                .state(Some(&folder), None)
                .unwrap()
                .state
                .datasets
                .len(),
            2
        );
        assert!(remote.state(None, None).unwrap().state.datasets.is_empty());
        let err = remote.undo(Some(&dir.path().join("nowhere.digiplot")));
        assert!(err.unwrap_err().contains("no open tab holds"));
        assert_eq!(
            remote.save(Some(&folder)).unwrap().folder,
            folder,
            "a background tab is saved by its folder"
        );
        assert_eq!(on_disk(&folder).figures[0].datasets.len(), 2);
    }

    /// A 100 x 60 PNG, white with a blue 10 px block at (20, 10), as `name` in `dir`.
    fn blue_plot(dir: &Path, name: &str) -> PathBuf {
        let (w, h) = (100u32, 60u32);
        let mut pixels = vec![255u8; (w * h * 4) as usize];
        for y in 10..20 {
            for x in 20..30 {
                let i = ((y * w + x) * 4) as usize;
                pixels[i..i + 3].copy_from_slice(&[0, 0, 255]);
            }
        }
        let path = dir.join(name);
        RgbaImage::from_raw(w, h, pixels)
            .unwrap()
            .save(&path)
            .unwrap();
        path
    }

    /// Undo steps the tab's History has.
    fn depth(tabs: &mut Tabs) -> usize {
        let mut copy = s(tabs).history.clone();
        let mut n = 0;
        while copy.undo() {
            n += 1;
        }
        n
    }

    /// Live mode with two Figures, end to end: the real `Remote` client of `digiplot-mcp` against
    /// the real dispatcher. A call with `figure` acts on that Figure as one undo step and never
    /// changes the Figure the window shows.
    #[test]
    fn a_figure_argument_acts_on_that_figure_without_changing_the_one_the_window_shows() {
        let dir = tempfile::tempdir().unwrap();
        let shared: Arc<Mutex<Tabs>> = Arc::new(Mutex::new(Tabs::new()));
        let window = Arc::clone(&shared);
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener, move |request| {
            dispatch(&mut window.lock().unwrap(), request).reply
        });
        let mut remote = Remote::new(port);
        let folder = remote
            .new_project(&plot(dir.path()), dir.path())
            .unwrap()
            .folder;

        // A second Figure from a file: one undo step, with the Shared metadata, and the window
        // keeps showing the first one.
        let steps = depth(&mut shared.lock().unwrap());
        let added = remote
            .add_figure(None, &blue_plot(dir.path(), "second.png"), Some("Fig. 2"))
            .unwrap();
        assert_eq!(
            (added.figure.index, added.figure.slug.as_str()),
            (1, "second")
        );
        assert!(!added.figure.active);
        assert_eq!(added.metadata.figure.as_deref(), Some("Fig. 2"));
        {
            let mut tabs = shared.lock().unwrap();
            assert_eq!(depth(&mut tabs), steps + 1, "one undo step");
            assert_eq!(s(&mut tabs).active_figure, 0);
            assert!(s(&mut tabs).is_dirty());
        }
        let figures = remote.list_figures(None).unwrap();
        assert_eq!(figures.len(), 2);
        assert!(figures[0].active && !figures[1].active, "{figures:?}");
        assert_eq!(figures[1].name.as_deref(), Some("Fig. 2"));

        // An Operation with `figure`, by slug: Figure 1 changes, Figure 0 and the shown Figure do
        // not, and it is one undo step. auto_trace reads Figure 1's own image (the blue block),
        // not the shown one's (the red block).
        let second: FigureRef = "second".into();
        let steps = depth(&mut shared.lock().unwrap());
        let o = remote
            .apply(
                None,
                Some(&second),
                Operation::AddDataset {
                    name: "blob".into(),
                    colour: Some(ColourSpec::Hex("#0000ff".into())),
                },
            )
            .unwrap();
        assert!(o.changed && o.dataset == Some(0));
        {
            let mut tabs = shared.lock().unwrap();
            assert_eq!(depth(&mut tabs), steps + 1, "one undo step");
            assert_eq!(
                s(&mut tabs).active_figure,
                0,
                "the window still shows Figure 0"
            );
            assert!(s(&mut tabs).project().figures[0].datasets.is_empty());
            assert_eq!(s(&mut tabs).project().figures[1].datasets.len(), 1);
        }
        let traced = remote
            .apply(
                None,
                Some(&1.into()),
                Operation::AutoTrace {
                    dataset: "blob".into(),
                    kind: TraceKind::Markers,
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
        let state = remote.state(None, Some(&second)).unwrap().state;
        let point = &state.datasets[0].points[0];
        assert!(
            (point.px - 25.0).abs() < 1.0 && (point.py - 15.0).abs() < 1.0,
            "{point:?}"
        );
        assert_eq!(
            (state.figure, state.figure_slug.as_str(), state.figure_count),
            (1, "second", 2)
        );
        assert_eq!(
            remote
                .image_colours(None, Some(&second), None)
                .unwrap()
                .first(),
            Some(&[0, 0, 255])
        );
        assert_eq!(
            remote.image_colours(None, None, None).unwrap().first(),
            Some(&RED),
            "no `figure`: the Figure the window shows"
        );
        let view = remote
            .view(ViewRequest {
                figure: Some(second.clone()),
                ..ViewRequest::default()
            })
            .unwrap();
        assert_eq!((view.info.width, view.info.height), (100, 60));
        assert!(
            remote
                .detect_axes(None, Some(&second), None)
                .unwrap()
                .x_axis
                .is_none()
        );

        // Without `figure` the shown Figure is acted on, as an older client always did.
        let o = remote
            .apply(
                None,
                None,
                Operation::AddDataset {
                    name: "OH".into(),
                    colour: Some(ColourSpec::Rgb(RED)),
                },
            )
            .unwrap();
        assert_eq!(o.dataset, Some(0));
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .session_mut()
                .unwrap()
                .project()
                .figures[0]
                .datasets
                .len(),
            1
        );
        assert_eq!(remote.state(None, None).unwrap().state.figure, 0);

        // A Figure the Project does not have is refused with the Figures listed, and nothing
        // changes.
        let before = shared
            .lock()
            .unwrap()
            .session_mut()
            .unwrap()
            .history
            .clone();
        for wrong in [FigureRef::Index(2), FigureRef::from("nope")] {
            let err = remote
                .apply(None, Some(&wrong), Operation::ClearCrop)
                .unwrap_err();
            assert!(
                err.contains("0 `fig`") && err.contains("1 `second`"),
                "{err}"
            );
        }
        assert_eq!(
            shared.lock().unwrap().session_mut().unwrap().history,
            before
        );

        // One more request with `figure`: the next undo is exactly that step. Undo shows the
        // Figure the step changed, as the user's Ctrl+Z does.
        remote
            .apply(
                None,
                Some(&second),
                Operation::RenameDataset {
                    dataset: 0.into(),
                    name: "blob2".into(),
                },
            )
            .unwrap();
        remote.undo(None).unwrap();
        {
            let mut tabs = shared.lock().unwrap();
            let session = s(&mut tabs);
            assert_eq!(session.project().figures[1].datasets[0].name, "blob");
            assert_eq!(
                session.active_figure, 1,
                "the undone step's Figure is shown"
            );
        }

        // CSV of one Figure, and Export all of the Project, in the window's unsaved state.
        let p = |px, py, value| digiplot_core::CalibrationPoint { px, py, value };
        remote
            .apply(
                None,
                Some(&second),
                Operation::SetCalibration {
                    x1: p(0.0, 60.0, 0.0),
                    x2: p(100.0, 60.0, 10.0),
                    y1: p(0.0, 60.0, 0.0),
                    y2: p(0.0, 0.0, 6.0),
                    x_scale: None,
                    y_scale: None,
                    rotation_correction: None,
                },
            )
            .unwrap();
        let csv = remote
            .export_csv(None, Some(&second), CsvLayout::Long)
            .unwrap();
        assert!(csv.csv.is_absolute() && csv.csv.is_file());
        assert!(
            csv.csv.starts_with(folder.join("figures/second")),
            "{:?}",
            csv.csv
        );
        assert!(
            csv.text.starts_with("dataset,x,y\nblob,2.5,"),
            "{}",
            csv.text
        );
        let out = dir.path().join("all");
        let all = remote.export_all(None, &out, CsvLayout::Wpd).unwrap();
        assert_eq!(all.written.len(), 3, "{all:?}");
        assert_eq!(all.skipped.len(), 1, "Figure 0 is not calibrated: {all:?}");
        assert_eq!(all.skipped[0].figure, "fig");
        let exported = remote.export(None, Some(&second)).unwrap();
        assert!(exported.export.starts_with(folder.join("figures/second")));

        // An old client's request, with no `figure` field, parses and acts on the shown Figure.
        let old: Request = serde_json::from_str(
            r#"{"request": "apply", "op": {"op": "add_dataset", "name": "OLD"}}"#,
        )
        .unwrap();
        let handled = dispatch(&mut shared.lock().unwrap(), old);
        assert!(
            matches!(handled.reply, Reply::Outcome(_)),
            "{:?}",
            handled.reply
        );
    }

    #[test]
    fn a_change_to_a_figure_the_tab_does_not_show_is_not_followed_on_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = window(dir.path());
        let id = tabs.active().id;
        let handled = dispatch(
            &mut tabs,
            Request::AddFigure {
                image: blue_plot(dir.path(), "second.png"),
                name: None,
                project: None,
            },
        );
        assert_eq!(handled.change, Change::OtherFigure { tab: id });
        assert!(handled.status.unwrap().contains("Ctrl+Z"));
        let on = |figure: usize| Request::Apply {
            op: Operation::SetCrop {
                x: 5.0,
                y: 5.0,
                width: 30.0,
                height: 20.0,
            },
            project: None,
            figure: Some(figure.into()),
        };
        // The Figure shown is an ordinary edit (the window frames it); the other one is not.
        let handled = dispatch(&mut tabs, on(1));
        assert_eq!(handled.change, Change::OtherFigure { tab: id });
        assert!(handled.status.unwrap().contains("Figure second"));
        assert_eq!(s(&mut tabs).project().figures[1].crop.unwrap().x, 5.0);
        assert!(s(&mut tabs).figure().crop.is_none());
        let handled = dispatch(&mut tabs, on(0));
        assert_eq!(handled.change, edited(&tabs, true, false));
        // A no-op on the other Figure is no change either.
        let handled = dispatch(&mut tabs, on(1));
        assert_eq!(handled.change, Change::None);
        assert_eq!(s(&mut tabs).active_figure, 0);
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
