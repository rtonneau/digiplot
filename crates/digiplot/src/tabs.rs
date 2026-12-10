//! The window's tabs: each tab is one open Project with its own History, Save state (dirty mark),
//! view and interaction state, or the Start page when it holds no Project. Pure Rust, no Slint, so
//! it is unit-tested: where an opened Project goes (fills the empty tab you are on, else a new
//! tab, or switches to the tab that already holds it), which tab stays active after a close, what
//! closing or quitting must ask, and how the tabs saved in the Settings come back.
//!
//! `main.rs` wires this to the window; `control.rs` drives the active tab for an agent (Live
//! mode). A change to the list of tabs or to the active tab is not saved here: the App keeps the
//! Settings in step (see `App::persist_tabs`).
//!
//! A [`Session`] is the Project folder's side of an open Project: its [`ProjectFile`] (the
//! two-writer guard, where each Figure's files are) and the autosave of a Draft, around the
//! editor session of `digiplot_core::editor::session` (History, saved state, the Figure shown
//! with its view and image, the dirty mark), which the web build shares. Where a Session needs
//! the image of a Figure it has not shown, it is read from the folder here.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

use digiplot_core::editor::session::{ImageStamp, Resynced, Session as EditorSession, StepOutcome};
use digiplot_core::editor::storage::Storage;
use digiplot_core::project_file::{FILE_SUFFIX, project_file_stem};
use digiplot_core::{
    Figure, IoError, Moved, Project, ProjectBytes, ProjectFile, RgbaImage, StepReport,
};

use crate::settings::is_under;
use crate::state::{Calibrate, Drag, MarkerSelection, Mode, Selection};

/// An open Project: its folder (with the stamp of `project.json` as last read or written, for
/// the two-writer guard) and the editor session that keeps its History, the state last saved, the
/// Figure shown (its image, view and edits) and the view of that image. A Session derefs to the
/// editor session, so the window code reads `s.history`, `s.view` and `s.image` as fields of one
/// struct; what needs the folder (the images of Figures not shown yet, the saves) is a method
/// of the Session itself.
pub struct Session {
    pub file: ProjectFile,
    editor: EditorSession,
    /// The Project as it was when the last autosave of a Draft failed (the files changed on disk,
    /// say): not tried again until the Project changes (see [`Session::autosave_due`]).
    autosave_failed: Option<Project>,
}

impl Deref for Session {
    type Target = EditorSession;

    fn deref(&self) -> &EditorSession {
        &self.editor
    }
}

impl DerefMut for Session {
    fn deref_mut(&mut self) -> &mut EditorSession {
        &mut self.editor
    }
}

/// The stamp of the image copy of `figure` in `folder`: its length and modification time, none if
/// it cannot be read.
fn image_stamp(figure: &Figure, folder: &Path) -> ImageStamp {
    std::fs::metadata(figure.image_path(folder))
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// The Project folder as the [`Storage`] of an editor session: each Figure's image is read from
/// its folder (see [`ProjectFile::figure_folder`]), and a write is the guarded save of the
/// [`ProjectFile`]. Made for one call, from a shared borrow of the file (to read, as an image
/// request does: a write is refused) or an exclusive one.
enum FolderStorage<'a> {
    Read(&'a ProjectFile),
    ReadWrite(&'a mut ProjectFile),
}

impl FolderStorage<'_> {
    fn file(&self) -> &ProjectFile {
        match self {
            Self::Read(file) => file,
            Self::ReadWrite(file) => file,
        }
    }
}

impl Storage for FolderStorage<'_> {
    fn image_stamp(&self, figure: &Figure) -> ImageStamp {
        image_stamp(figure, &self.file().figure_folder(figure))
    }

    fn read_image(&self, figure: &Figure) -> Result<Vec<u8>, IoError> {
        let path = figure.image_path(&self.file().figure_folder(figure));
        std::fs::read(&path).map_err(|e| IoError::BadImage(path, e.to_string()))
    }

    fn write_project(&mut self, project: &Project) -> Result<(), IoError> {
        match self {
            Self::ReadWrite(file) => file.save_checked(project),
            Self::Read(_) => Err(IoError::Io(std::io::Error::other(
                "the Project folder was opened to read",
            ))),
        }
    }

    fn can_save_in_place(&self) -> bool {
        matches!(self.file().changed_on_disk(), Ok(false))
    }

    fn has_images(&self, project: &Project) -> bool {
        self.file().has_images(project)
    }
}

impl Session {
    /// A Project as opened or created, with the image of its first Figure decoded.
    pub fn new(file: ProjectFile, project: Project) -> Result<Self, IoError> {
        let figure = &project.figures[0];
        let folder = file.figure_folder(figure);
        let stamp = image_stamp(figure, &folder);
        let image = figure.load_image(&folder)?.to_rgba8();
        Ok(Self {
            file,
            editor: EditorSession::new(project, image, stamp),
            autosave_failed: None,
        })
    }

    /// The folder file and the editor session as two borrows, for a call that changes one while
    /// it reads the other (a Figure made in the folder from the Project's History, say): the
    /// Session itself cannot lend both at once, as the editor session is reached through it.
    pub fn parts(&mut self) -> (&mut ProjectFile, &mut EditorSession) {
        (&mut self.file, &mut self.editor)
    }

    /// True if Figure `index` of the Project is the one shown.
    pub fn shows_figure(&self, index: usize) -> bool {
        self.editor.shows_figure(index)
    }

    /// The decoded image of the Figure at `index`, for a request (an agent's) that names a Figure
    /// without showing it: the shown image, a parked one, else read from the Figure's folder. The
    /// Session is not changed: the Figure shown stays shown and nothing is parked.
    pub fn image_of(&self, index: usize) -> Result<RgbaImage, String> {
        self.editor
            .image_of(index, &FolderStorage::Read(&self.file))
    }

    /// Drop what is kept for the Figure with `slug` while it is not shown (its view and image):
    /// to call when that Figure is removed, or its add undone, so a Figure that later takes the
    /// slug starts afresh (see [`EditorSession::forget_figure`]).
    pub fn forget_figure(&mut self, slug: &str) {
        self.editor.forget_figure(slug);
    }

    /// Show and edit the Figure at `index`: the shown Figure's view (zoom, pan, framing) and
    /// image are kept for when it is shown again, and the Figure's own come back (a Figure not
    /// shown before is read from its folder and framed). True if the Figure changed; false for
    /// the Figure already shown (the index it has now becomes the active one, as after a Figure
    /// before it was removed) and for an index that names none. On an error (its image cannot
    /// be read) nothing changes.
    pub fn set_active_figure(&mut self, index: usize) -> Result<bool, IoError> {
        self.editor
            .set_active_figure(index, &FolderStorage::Read(&self.file))
    }

    /// After a change that may have changed the list of Figures (a Figure added or removed, an
    /// undo or a redo of either): put the Session on the Figure it should show, and keep
    /// `active_figure` inside the Project (see [`EditorSession::resync`]).
    pub fn resync(&mut self, prefer: Option<usize>) -> Resynced {
        self.editor.resync(prefer, &FolderStorage::Read(&self.file))
    }

    /// [`Session::resync`] after an undo or a redo that reported `report`, when the Project had
    /// `figures_before` Figures before the step (see [`EditorSession::follow_step`]).
    pub fn follow_step(&mut self, report: StepReport, figures_before: usize) -> Resynced {
        self.editor
            .follow_step(report, figures_before, &FolderStorage::Read(&self.file))
    }

    /// Undo (`back`) or redo one step of the History and follow it to the Figure it changed
    /// (see [`EditorSession::step`]); `None` if there is no step to take.
    pub fn step(&mut self, back: bool) -> Option<StepOutcome> {
        self.editor.step(back, &FolderStorage::Read(&self.file))
    }

    /// The Project was saved as `project`: it is the state last saved. The Save deleted the
    /// folders of the Figures it no longer lists, so the History forgets the steps that would
    /// bring one back (see [`History::prune`](digiplot_core::History::prune)).
    pub fn saved_as(&mut self, project: Project) {
        self.editor
            .saved_as(project, &FolderStorage::Read(&self.file));
    }

    /// Save the Project to its folder through the two-writer guard (never over files changed on
    /// disk), and make it the state last saved (see [`EditorSession::save`]).
    pub fn save(&mut self) -> Result<(), IoError> {
        self.editor
            .save(&mut FolderStorage::ReadWrite(&mut self.file))
    }

    /// The Project has changes not written to its folder, and writing them has not just failed:
    /// what a Draft is autosaved for (see [`Session::autosave`]).
    pub fn autosave_due(&self) -> bool {
        self.is_dirty() && self.autosave_failed.as_ref() != Some(self.editor.project())
    }

    /// Write a Draft after a change (see [`ProjectFile::autosave`]: the two-writer guard applies,
    /// and nothing is deleted, so no undo step is lost). On an error the Project is not tried
    /// again until it changes.
    pub fn autosave(&mut self) -> Result<(), IoError> {
        let project = self.editor.project().clone();
        match self.file.autosave(&project) {
            Ok(()) => {
                self.editor.saved = project;
                self.autosave_failed = None;
                Ok(())
            }
            Err(e) => {
                self.autosave_failed = Some(project);
                Err(e)
            }
        }
    }

    /// The first Save of a Draft: move its folder to `target` (the new `<name>.digiplot` folder
    /// itself), name the Project `name`, and save it there through the two-writer guard
    /// (`overwrite`: over files changed on disk, which only the user may agree to). `Err`: the
    /// folder did not move and nothing changed. After a move that is not saved (`saved` is an
    /// error), the Project is at its new place, unsaved like any other.
    pub fn save_draft_as(
        &mut self,
        target: &Path,
        name: &str,
        overwrite: bool,
    ) -> Result<DraftSaved, IoError> {
        let moved = self.file.move_to(target)?;
        // The Project is called what its folder is; an undo step like any rename.
        self.editor.name_project(name);
        let project = self.editor.project().clone();
        let saved = if overwrite {
            self.file.save_overwriting(&project)
        } else {
            self.file.save_checked(&project)
        };
        if saved.is_ok() {
            // The Save deleted the folders of removed Figures: no undo brings one back.
            self.saved_as(project);
            self.autosave_failed = None;
        }
        Ok(DraftSaved { moved, saved })
    }

    pub fn folder(&self) -> &Path {
        self.file.folder()
    }

    pub fn project(&self) -> &Project {
        self.editor.project()
    }

    /// The Figure the tab shows and edits (see [`EditorSession::active_figure`]).
    pub fn figure(&self) -> &Figure {
        self.editor.figure()
    }

    /// The folder of the Figure the tab shows: where its image copy is and its Exports go
    /// (`figures/<slug>/`, or the Project folder until a save migrates a format-1 folder).
    pub fn figure_folder(&self) -> PathBuf {
        self.file.figure_folder(self.figure())
    }

    pub fn is_dirty(&self) -> bool {
        self.editor.is_dirty()
    }

    /// Opening this Project again should reload it: it has no unsaved changes and `project.json`
    /// changed on disk since it was read or saved (another writer). With unsaved changes, or
    /// nothing changed, opening it again just shows it.
    pub fn is_stale(&self) -> Result<bool, IoError> {
        Ok(!self.is_dirty() && self.file.changed_on_disk()?)
    }
}

/// What [`Session::save_draft_as`] did once the folder had moved.
#[derive(Debug)]
pub struct DraftSaved {
    pub moved: Moved,
    /// Whether the Project was then saved in its new folder.
    pub saved: Result<(), IoError>,
}

/// A path as an absolute one (the working directory is not the user's, nor an agent's).
pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// True if two paths name the same folder (resolved when they exist, else compared as absolute
/// paths).
pub fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => absolute(a) == absolute(b),
    }
}

/// A Project with changes not saved: what closing its tab, or quitting, must ask about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsaved {
    /// The tab's id (see [`Tab::id`]).
    pub id: u64,
    pub name: String,
    pub folder: PathBuf,
}

/// One tab: a Project (none: the Start page) and the interaction state that belongs to it. What
/// is not per Project (the brush, the Loupe, the settings) stays in the App.
pub struct Tab {
    /// Stable for the life of the tab (an index shifts when another tab closes).
    pub id: u64,
    pub session: Option<Session>,
    pub mode: Mode,
    pub drag: Drag,
    /// The active Dataset and the selected Point.
    pub selection: Selection,
    /// The listed markers selected in the Markers table (of the active Dataset).
    pub marker_selection: MarkerSelection,
    /// The Datasets panel shows the Markers table instead of the Points table.
    pub markers_view: bool,
    /// The Calibration run in progress and the selected Calibration cross.
    pub calibrate: Calibrate,
    /// The eyedropper is armed: the next click on the canvas reads a colour from the image. The
    /// mode is unchanged, so it is the one the click returns to.
    pub eyedropper: bool,
    /// The Export folder: where Export all... last wrote a file in this tab. In memory for this
    /// run only (not in the Settings, not in the Project).
    pub export_folder: Option<PathBuf>,
}

impl Tab {
    fn new(id: u64, session: Option<Session>) -> Self {
        let mut selection = Selection::default();
        if let Some(s) = &session {
            selection.normalise(s.figure());
        }
        Self {
            id,
            session,
            mode: Mode::Navigate,
            drag: Drag::None,
            selection,
            marker_selection: MarkerSelection::default(),
            markers_view: false,
            calibrate: Calibrate::default(),
            eyedropper: false,
            export_folder: None,
        }
    }

    /// The tab holds no Project: it shows the Start page.
    pub fn is_empty(&self) -> bool {
        self.session.is_none()
    }

    pub fn is_dirty(&self) -> bool {
        self.session.as_ref().is_some_and(Session::is_dirty)
    }

    pub fn folder(&self) -> Option<&Path> {
        self.session.as_ref().map(Session::folder)
    }

    /// Name on the tab: the Project's, or "New tab" for the Start page.
    pub fn title(&self) -> String {
        match &self.session {
            Some(s) => s.project().name.clone(),
            None => "New tab".into(),
        }
    }

    /// What closing this tab must ask about, if its Project has unsaved changes.
    pub fn unsaved(&self) -> Option<Unsaved> {
        self.session.as_ref().filter(|s| s.is_dirty())?;
        self.as_unsaved()
    }

    /// This tab's Project as something to ask about, changed or not.
    fn as_unsaved(&self) -> Option<Unsaved> {
        let s = self.session.as_ref()?;
        Some(Unsaved {
            id: self.id,
            name: s.project().name.clone(),
            folder: s.folder().to_path_buf(),
        })
    }

    /// Another Figure is shown: the selection and the Calibration run belong to the Figure that
    /// was shown, so they start afresh (a run starts in Calibrate mode when the new Figure has no
    /// Calibration), and a drag or the eyedropper is dropped.
    pub fn figure_switched(&mut self) {
        self.drag = Drag::None;
        self.eyedropper = false;
        let Some(s) = &self.session else {
            return;
        };
        self.calibrate = if self.mode == Mode::Calibrate {
            Calibrate::start(&s.figure().calibration)
        } else {
            Calibrate::default()
        };
        self.selection = Selection::default();
        self.marker_selection.clear();
        self.selection.normalise(s.figure());
    }

    /// Show Figure `index` of the Project (see [`Session::set_active_figure`]), with the state
    /// that belongs to the Figure starting afresh when it changed.
    pub fn show_figure(&mut self, index: usize) -> Result<bool, IoError> {
        let Some(s) = self.session.as_mut() else {
            return Ok(false);
        };
        let changed = s.set_active_figure(index)?;
        if changed {
            self.figure_switched();
        }
        Ok(changed)
    }

    /// Undo (`back`) or redo one step of the Project's History. A step that changed another
    /// Figure switches to that Figure first (and one that added or removed a Figure keeps the
    /// active one in range), so the change is seen where it happened.
    pub fn step_history(&mut self, back: bool) -> Stepped {
        let mut out = Stepped::default();
        let Some(s) = self.session.as_mut() else {
            return out;
        };
        let Some(step) = s.step(back) else {
            return out;
        };
        out.done = true;
        let resynced = step.resynced;
        out.error = resynced.error.map(|e| e.to_string());
        out.figure_switched = resynced.changed;
        if resynced.changed {
            self.figure_switched();
        } else {
            out.crop_changed = step.crop_changed;
            // Indexes may now name other Points: drop the selected one.
            self.selection.point = None;
            self.marker_selection.clear();
            self.selection.normalise(s.figure());
            // A run's pending crosses are dropped (the value fields follow the Calibration again).
            self.calibrate.typed = None;
            if self.mode == Mode::Calibrate {
                self.calibrate.after_history(&s.figure().calibration);
            }
        }
        out
    }

    /// The window moves to another tab: drop what only makes sense under the pointer (a drag, the
    /// armed eyedropper) and end the run of arrow-key nudges.
    fn leave(&mut self) {
        self.drag = Drag::None;
        self.eyedropper = false;
        if let Some(s) = &mut self.session {
            s.history.end_run();
        }
    }
}

/// What [`Tab::step_history`] did.
#[derive(Debug, Default)]
pub struct Stepped {
    /// There was a step to take.
    pub done: bool,
    /// The step changed another Figure than the one shown (or removed the one shown): the tab
    /// shows that Figure now.
    pub figure_switched: bool,
    /// The Crop region of the Figure shown changed (when the Figure is the same one).
    pub crop_changed: bool,
    /// Why the Figure the step changed could not be shown, if it could not.
    pub error: Option<String>,
}

/// Where [`Tabs::open`] put a Project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// The active tab was empty (the Start page): the Project fills it.
    Filled(usize),
    /// A new tab holds it.
    Added(usize),
    /// It was open already: its tab is the active one now, and nothing was loaded.
    Switched(usize),
}

/// What the user's Open of a Project that is open already comes to: its tab (`index`, `id`) is
/// shown, after being read again from disk if `reload`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenAgain {
    pub index: usize,
    pub id: u64,
    /// The tab has no unsaved changes and `project.json` changed on disk since (see
    /// [`Session::is_stale`]).
    pub reload: bool,
}

/// The window's tabs and which one is active. There is always at least one: closing the last
/// leaves an empty tab (the Start page).
pub struct Tabs {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    /// Where the Drafts live (ADR 0009), if known: a Project whose folder is under it is a Draft
    /// (see [`Tabs::is_draft`]).
    drafts: Option<PathBuf>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self::new()
    }
}

impl Tabs {
    /// One empty tab.
    pub fn new() -> Self {
        Self::from_sessions(Vec::new(), None)
    }

    /// A tab per session, the one at `active` (default: the last) active; one empty tab if there
    /// is none.
    pub fn from_sessions(sessions: Vec<Session>, active: Option<usize>) -> Self {
        let mut tabs = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            drafts: None,
        };
        for session in sessions {
            let tab = tabs.fresh(Some(session));
            tabs.tabs.push(tab);
        }
        if tabs.tabs.is_empty() {
            let tab = tabs.fresh(None);
            tabs.tabs.push(tab);
        }
        tabs.active = active
            .filter(|a| *a < tabs.tabs.len())
            .unwrap_or(tabs.tabs.len() - 1);
        tabs
    }

    fn fresh(&mut self, session: Option<Session>) -> Tab {
        self.next_id += 1;
        Tab::new(self.next_id, session)
    }

    /// Make `index` the active tab, leaving the one that was.
    fn set_active(&mut self, index: usize) {
        if index != self.active {
            self.tabs[self.active].leave();
            self.active = index;
        }
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn get(&self, index: usize) -> Option<&Tab> {
        self.tabs.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Tab> {
        self.tabs.get_mut(index)
    }

    /// The tab with `id`, if it is still open: what a dialog that began on one tab acts on.
    pub fn by_id_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// The Crop region of tab `id` changed while another tab was shown: have the tab framed
    /// again when it is shown (`App::sync_view` fits only a view the user has not zoomed or
    /// panned, so a view they did move would keep the old region).
    pub fn frame_when_shown(&mut self, id: u64) {
        if let Some(s) = self.by_id_mut(id).and_then(|t| t.session.as_mut()) {
            s.auto_fit = true;
        }
    }

    /// The tab `id` is the active one: what a text field typed on that tab may still write to.
    pub fn is_active_id(&self, id: u64) -> bool {
        self.active().id == id
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter()
    }

    /// The Project of the active tab, if it has one.
    pub fn session(&self) -> Option<&Session> {
        self.active().session.as_ref()
    }

    pub fn session_mut(&mut self) -> Option<&mut Session> {
        self.active_mut().session.as_mut()
    }

    /// The current index of the tab with `id`.
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// The tab that holds the Project in `folder`, if it is open.
    pub fn find(&self, folder: &Path) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| t.folder().is_some_and(|f| same_folder(f, folder)))
    }

    /// If the Project in `folder` is open, what opening it again does (see [`OpenAgain`]).
    pub fn open_again(&self, folder: &Path) -> Option<Result<OpenAgain, IoError>> {
        let index = self.find(folder)?;
        let tab = &self.tabs[index];
        let session = tab.session.as_ref()?;
        Some(session.is_stale().map(|reload| OpenAgain {
            index,
            id: tab.id,
            reload,
        }))
    }

    /// `+`: a new empty tab (the Start page), made active.
    pub fn new_tab(&mut self) -> usize {
        let tab = self.fresh(None);
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.set_active(index);
        index
    }

    /// Show `index`; true if it was not the active tab already (false too for no such tab).
    pub fn activate(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() || index == self.active {
            return false;
        }
        self.set_active(index);
        true
    }

    /// Put an opened Project in a tab and make it active: the active tab if it is empty (opening
    /// from the Start page fills it), else a new one at the end. A Project that is open already
    /// switches to its tab instead, and `session` is dropped.
    pub fn open(&mut self, session: Session) -> Opened {
        if let Some(index) = self.find(session.folder()) {
            self.set_active(index);
            return Opened::Switched(index);
        }
        if self.active().is_empty() {
            let index = self.active;
            self.replace(index, session);
            return Opened::Filled(index);
        }
        let tab = self.fresh(Some(session));
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.set_active(index);
        Opened::Added(index)
    }

    /// Replace the Project of tab `index` (it was reloaded from disk) with a fresh state, and make
    /// the tab active.
    pub fn reopen(&mut self, index: usize, session: Session) {
        if index < self.tabs.len() {
            self.replace(index, session);
        }
    }

    fn replace(&mut self, index: usize, session: Session) {
        self.set_active(index);
        let id = self.tabs[index].id;
        self.tabs[index] = Tab::new(id, Some(session));
    }

    /// Close tab `index` and return it. Asking about unsaved changes is the caller's (see
    /// [`Tabs::unsaved`]). The active tab stays the same one, unless it is the one closed: then
    /// the tab that followed it, else the one before. Closing the last tab leaves an empty one.
    pub fn close(&mut self, index: usize) -> Option<Tab> {
        if index >= self.tabs.len() {
            return None;
        }
        if index == self.active {
            self.tabs[index].leave();
        }
        let closed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            let tab = self.fresh(None);
            self.tabs.push(tab);
            self.active = 0;
        } else if index < self.active || self.active >= self.tabs.len() {
            self.active -= 1;
        }
        Some(closed)
    }

    /// Where the Drafts live: a Project in a folder under it is a Draft.
    pub fn set_drafts_dir(&mut self, dir: Option<PathBuf>) {
        self.drafts = dir;
    }

    /// True if `folder` is a Draft: under the drafts directory. Nothing on disk says so (ADR 0009).
    pub fn is_draft(&self, folder: &Path) -> bool {
        is_draft(folder, self.drafts.as_deref())
    }

    /// True if the Project of tab `tab` is a Draft.
    fn tab_is_draft(&self, tab: &Tab) -> bool {
        tab.folder().is_some_and(|f| self.is_draft(f))
    }

    /// The tabs with unsaved changes, in tab order. A Draft is not among them: it is written
    /// after every change, and closing it asks something else (see [`Tabs::drafts`]).
    pub fn unsaved(&self) -> Vec<Unsaved> {
        self.tabs
            .iter()
            .filter(|t| !self.tab_is_draft(t))
            .filter_map(Tab::unsaved)
            .collect()
    }

    /// The tabs that hold a Draft, in tab order: closing one, or quitting, asks Save, Keep draft
    /// or Discard, even when it has no change since the last autosave.
    pub fn drafts(&self) -> Vec<Unsaved> {
        self.tabs
            .iter()
            .filter(|t| self.tab_is_draft(t))
            .filter_map(Tab::as_unsaved)
            .collect()
    }

    /// What closing tab `index` must ask (see [`CloseAsk`]).
    pub fn close_ask(&self, index: usize) -> CloseAsk {
        let Some(tab) = self.tabs.get(index) else {
            return CloseAsk::Nothing;
        };
        if self.tab_is_draft(tab) {
            return tab.as_unsaved().map_or(CloseAsk::Nothing, CloseAsk::Draft);
        }
        tab.unsaved().map_or(CloseAsk::Nothing, CloseAsk::Discard)
    }

    /// The ids of the tabs whose Draft has a change not written yet, which a drag in progress
    /// delays (it is written when the drag ends): autosave these after every step of the History.
    /// A Project that is not a Draft is never listed.
    pub fn drafts_to_write(&self) -> Vec<u64> {
        self.tabs
            .iter()
            .filter(|t| t.drag == Drag::None && self.tab_is_draft(t))
            .filter(|t| t.session.as_ref().is_some_and(Session::autosave_due))
            .map(|t| t.id)
            .collect()
    }

    /// What the Settings keep to reopen the tabs at the next start: the folder of every tab with a
    /// Project, in order, and the active tab's (none when the Start page is the active tab).
    pub fn saved_state(&self) -> (Vec<PathBuf>, Option<PathBuf>) {
        let folders = self
            .tabs
            .iter()
            .filter_map(|t| t.folder().map(absolute))
            .collect();
        (folders, self.active().folder().map(absolute))
    }
}

/// Open a Project folder for the window: [`ProjectFile::open`], and for a Draft (see
/// [`is_draft`]) also the opt-in that makes the folders of Figures an autosave kept after their
/// removal the Draft's to delete ([`ProjectFile::own_unlisted_figure_folders`]). Any other folder
/// may be written by another program (a Figure folder that is not listed yet may be its new one),
/// so it is opened as it is; headless and Live mode never opt in.
pub fn open_project(
    folder: &Path,
    drafts: Option<&Path>,
) -> Result<(ProjectFile, Project), IoError> {
    let (mut file, project) = ProjectFile::open(folder)?;
    if is_draft(folder, drafts) {
        file.own_unlisted_figure_folders();
    }
    Ok((file, project))
}

/// Open a Project file (`<name>.digiplot.zip`, see `digiplot_core::project_file`) as a new Project
/// folder `<name>.digiplot` in `parent` (`<name>-2`... when taken), opened like [`open_project`].
/// The Project is read and checked in memory first, so a file that is not a Project, or is
/// refused by the limits, writes nothing; a folder that cannot be opened after it was written is
/// removed again. Returns the Project file's name for the Project too (`<name>`).
pub fn open_project_zip(
    zip: &Path,
    parent: &Path,
    drafts: Option<&Path>,
) -> Result<(ProjectFile, Project), IoError> {
    let bytes = ProjectBytes::from_zip(&std::fs::read(zip)?)?;
    bytes.open()?;
    let name = project_file_stem(zip).unwrap_or_else(|| "project".to_string());
    let folder = bytes.write_new_folder(&name, parent)?;
    open_project(&folder, drafts).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}

/// Save as Project file: write the Project folder `folder` as the Project file `target`
/// (`<name>.digiplot.zip`, the folder's contents under `<name>.digiplot/`, `name` from `target`).
/// The file is written whole beside `target` and renamed over it, so an existing file is never
/// left half written.
pub fn save_project_zip(folder: &Path, target: &Path) -> Result<(), IoError> {
    let name = project_file_stem(target)
        .ok_or_else(|| IoError::ZipUnsafePath(target.display().to_string()))?;
    let zip = ProjectBytes::from_folder(folder)?.to_zip(&name)?;
    let temp = target.with_extension("zip.part");
    std::fs::write(&temp, zip)?;
    std::fs::rename(&temp, target).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })?;
    Ok(())
}

/// The Project file and the Project name for what the user typed in the Save as Project file
/// dialog: the ending `.digiplot.zip` is added when it is missing (whatever its case is, and not
/// replacing another extension: `Fig 2.1` is `Fig 2.1.digiplot.zip`; a bare `.zip` or
/// `.digiplot` is completed). `None` if the path has no usable name.
pub fn project_zip_target(chosen: &Path) -> Option<(PathBuf, String)> {
    let file = chosen.file_name()?.to_str()?;
    let lower = file.to_ascii_lowercase();
    let stem = [".digiplot.zip", ".zip", ".digiplot"]
        .iter()
        .find(|suffix| lower.ends_with(**suffix))
        .map_or(file, |suffix| &file[..file.len() - suffix.len()])
        .trim();
    if stem.is_empty() {
        return None;
    }
    Some((
        chosen.with_file_name(format!("{stem}{FILE_SUFFIX}")),
        stem.to_string(),
    ))
}

/// What closing a tab asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseAsk {
    /// Nothing: the tab is empty, or its Project is saved.
    Nothing,
    /// A saved Project with changes not saved: discard them?
    Discard(Unsaved),
    /// A Draft: Save, Keep draft or Discard.
    Draft(Unsaved),
}

/// True if `folder` is a Draft: under `drafts`, the drafts directory (none: there are no Drafts).
pub fn is_draft(folder: &Path, drafts: Option<&Path>) -> bool {
    drafts.is_some_and(|dir| is_under(folder, dir))
}

/// The Project folder and the Project name for what the user typed in the save dialog of a
/// Draft: the folder is `<name>.digiplot` (the suffix added when it is missing, whatever its case
/// is, and not replacing another extension: `Fig 2.1` is `Fig 2.1.digiplot`), the name what comes
/// before it. `None` if the path has no usable name.
pub fn project_target(chosen: &Path) -> Option<(PathBuf, String)> {
    const SUFFIX: &str = ".digiplot";
    let file = chosen.file_name()?.to_str()?;
    let stem = match file.len().checked_sub(SUFFIX.len()) {
        Some(at) if file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(SUFFIX) => {
            &file[..at]
        }
        _ => file,
    };
    let stem = stem.trim();
    if stem.is_empty() {
        return None;
    }
    Some((
        chosen.with_file_name(format!("{stem}{SUFFIX}")),
        stem.to_string(),
    ))
}

/// The line of a Project in the Recent Projects (the menu and the Start page): its folder name and
/// full path, and "Draft" for a Draft (see [`is_draft`]).
pub fn recent_title(folder: &Path, drafts: Option<&Path>) -> String {
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let kind = if is_draft(folder, drafts) {
        "Draft: "
    } else {
        ""
    };
    format!("{name}  ({kind}{})", folder.display())
}

/// Ask about each Project with unsaved changes, in tab order, and go on only if every answer
/// agrees to discard: the first refusal stops the asking (and the quit).
pub fn confirm_all(unsaved: &[Unsaved], ask: impl FnMut(&Unsaved) -> bool) -> bool {
    unsaved.iter().all(ask)
}

/// A saved tab that did not come back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub folder: PathBuf,
    pub reason: String,
}

/// The tabs read at start, and the saved ones that could not be opened.
pub struct Restored {
    pub tabs: Tabs,
    pub skipped: Vec<Skipped>,
}

/// Reopen the tabs saved in the Settings, each Project read fresh from disk (no undo history, no
/// unsaved changes). A folder that is gone, or that no longer holds a readable Project, is skipped
/// with its reason; a folder listed twice opens once. `active` is the tab to show: the last one
/// when it is `None` or was skipped.
pub fn restore(folders: &[PathBuf], active: Option<&Path>, drafts: Option<&Path>) -> Restored {
    let mut sessions: Vec<Session> = Vec::new();
    let mut skipped = Vec::new();
    for folder in folders {
        if sessions.iter().any(|s| same_folder(s.folder(), folder)) {
            continue;
        }
        match read_session(folder, drafts) {
            Ok(session) => sessions.push(session),
            Err(reason) => skipped.push(Skipped {
                folder: folder.clone(),
                reason,
            }),
        }
    }
    let active = active.and_then(|a| sessions.iter().position(|s| same_folder(s.folder(), a)));
    Restored {
        tabs: Tabs::from_sessions(sessions, active),
        skipped,
    }
}

fn read_session(folder: &Path, drafts: Option<&Path>) -> Result<Session, String> {
    if !folder.is_dir() {
        return Err("the folder no longer exists".into());
    }
    let (file, project) = open_project(folder, drafts).map_err(|e| e.to_string())?;
    Session::new(file, project).map_err(|e| format!("could not read its image: {e}"))
}

/// The notice for tabs that were not restored, `None` if all were.
pub fn skipped_notice(skipped: &[Skipped]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let list = skipped
        .iter()
        .map(|s| format!("{} ({})", s.folder.display(), s.reason))
        .collect::<Vec<_>>()
        .join("; ");
    let noun = match skipped.len() {
        1 => "1 saved tab was".to_string(),
        n => format!("{n} saved tabs were"),
    };
    Some(format!("{noun} not reopened: {list}."))
}

#[cfg(test)]
mod tests {
    use digiplot_core::RgbaImage;

    use super::*;

    /// A Project made from a small PNG named `name`, in `parent`.
    fn project(parent: &Path, name: &str) -> Session {
        let image = parent.join(format!("{name}.png"));
        RgbaImage::from_raw(8, 6, vec![255u8; 8 * 6 * 4])
            .unwrap()
            .save(&image)
            .unwrap();
        let (file, project) = ProjectFile::create(&image, parent).unwrap();
        Session::new(file, project).unwrap()
    }

    #[test]
    fn each_tab_keeps_its_own_export_folder_and_a_new_tab_has_none() {
        let mut tabs = Tabs::default();
        assert!(tabs.active().export_folder.is_none());
        tabs.active_mut().export_folder = Some(PathBuf::from("out-a"));
        tabs.new_tab();
        assert!(tabs.active().export_folder.is_none());
        tabs.active_mut().export_folder = Some(PathBuf::from("out-b"));
        tabs.activate(0);
        assert_eq!(tabs.active().export_folder, Some(PathBuf::from("out-a")));
        tabs.activate(1);
        assert_eq!(tabs.active().export_folder, Some(PathBuf::from("out-b")));
    }

    /// A Project folder `name.digiplot` made in `parent`, with a Dataset added and saved.
    fn saved_project(parent: &Path, name: &str) -> PathBuf {
        let mut session = project(parent, name);
        make_dirty(&mut session);
        session.save().unwrap();
        session.folder().to_path_buf()
    }

    #[test]
    fn save_as_project_file_then_open_gives_the_same_project_in_a_new_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = saved_project(dir.path(), "study");
        let target = dir.path().join("out").join("study.digiplot.zip");
        std::fs::create_dir(target.parent().unwrap()).unwrap();
        save_project_zip(&folder, &target).unwrap();
        assert!(target.is_file());
        assert!(!target.with_extension("zip.part").exists());

        // The zip holds the folder's contents under `study.digiplot/`.
        let read = ProjectBytes::from_zip(&std::fs::read(&target).unwrap()).unwrap();
        assert_eq!(read, ProjectBytes::from_folder(&folder).unwrap());

        let drafts = dir.path().join("drafts");
        let (file, opened) = open_project_zip(&target, &drafts, Some(&drafts)).unwrap();
        assert_eq!(file.folder(), drafts.join("study.digiplot"));
        assert_eq!(opened, Project::open(&folder).unwrap());
        assert_eq!(opened.figures[0].datasets[0].name, "OH");
        // It opens as a Draft session with its image.
        let session = Session::new(file, opened).unwrap();
        assert_eq!(session.image.dimensions(), (8, 6));
        assert!(!session.is_dirty());

        // Opened again, the name is taken: the next Draft is numbered.
        let (second, _) = open_project_zip(&target, &drafts, Some(&drafts)).unwrap();
        assert_eq!(second.folder(), drafts.join("study-2.digiplot"));
    }

    #[test]
    fn saving_over_a_project_file_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = saved_project(dir.path(), "study");
        let target = dir.path().join("study.digiplot.zip");
        std::fs::write(&target, b"old").unwrap();
        save_project_zip(&folder, &target).unwrap();
        assert!(ProjectBytes::from_zip(&std::fs::read(&target).unwrap()).is_ok());
    }

    #[test]
    fn a_hand_zipped_folder_opens() {
        let dir = tempfile::tempdir().unwrap();
        let folder = saved_project(dir.path(), "study");
        // The unwrapped layout: the folder's files at the root of the zip.
        let bytes = ProjectBytes::from_folder(&folder).unwrap();
        let wrapped = bytes.to_zip("anything").unwrap();
        let mut archive = zip_entries(&wrapped);
        for (name, _) in &mut archive {
            *name = name.split_once('/').unwrap().1.to_string();
        }
        let zip = dir.path().join("hand.digiplot.zip");
        std::fs::write(&zip, zip_from(&archive)).unwrap();
        let (file, opened) = open_project_zip(&zip, &dir.path().join("d"), None).unwrap();
        assert_eq!(file.folder(), dir.path().join("d").join("hand.digiplot"));
        assert_eq!(opened, Project::open(&folder).unwrap());
    }

    fn zip_entries(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
        use std::io::Read;
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        (0..archive.len())
            .map(|i| {
                let mut entry = archive.by_index(i).unwrap();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                (entry.name().unwrap().into_owned(), bytes)
            })
            .collect()
    }

    fn zip_from(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            writer.start_file(name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn a_bad_project_file_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = dir.path().join("drafts");
        let nothing_written =
            || !drafts.exists() || std::fs::read_dir(&drafts).unwrap().count() == 0;

        let not_zip = dir.path().join("a.digiplot.zip");
        std::fs::write(&not_zip, b"nope").unwrap();
        assert!(matches!(
            open_project_zip(&not_zip, &drafts, None),
            Err(IoError::BadZip(_))
        ));

        let unsafe_zip = dir.path().join("b.digiplot.zip");
        std::fs::write(
            &unsafe_zip,
            zip_from(&[("../project.json".to_string(), b"{}".to_vec())]),
        )
        .unwrap();
        assert!(matches!(
            open_project_zip(&unsafe_zip, &drafts, None),
            Err(IoError::ZipUnsafePath(_))
        ));

        // A zip with a project.json that is not a Project: read in memory first, nothing written.
        let bad = dir.path().join("c.digiplot.zip");
        std::fs::write(
            &bad,
            zip_from(&[("project.json".to_string(), b"{}".to_vec())]),
        )
        .unwrap();
        assert!(open_project_zip(&bad, &drafts, None).is_err());

        let gone = dir.path().join("gone.digiplot.zip");
        assert!(matches!(
            open_project_zip(&gone, &drafts, None),
            Err(IoError::Io(_))
        ));
        assert!(nothing_written());
    }

    #[test]
    fn the_save_dialog_name_of_a_project_file_gets_its_ending() {
        let target = |s: &str| project_zip_target(Path::new(s));
        let ok = |p: &str, n: &str| Some((PathBuf::from(p), n.to_string()));
        assert_eq!(
            target("d/Fig.digiplot.zip"),
            ok("d/Fig.digiplot.zip", "Fig")
        );
        assert_eq!(target("d/Fig"), ok("d/Fig.digiplot.zip", "Fig"));
        assert_eq!(target("d/Fig.zip"), ok("d/Fig.digiplot.zip", "Fig"));
        assert_eq!(target("d/Fig.DIGIPLOT"), ok("d/Fig.digiplot.zip", "Fig"));
        assert_eq!(target("d/Fig 2.1"), ok("d/Fig 2.1.digiplot.zip", "Fig 2.1"));
        assert_eq!(target("d/.zip"), None);
        assert_eq!(target("d/ .digiplot.zip"), None);
    }

    fn titles(tabs: &Tabs) -> Vec<String> {
        tabs.iter().map(Tab::title).collect()
    }

    fn make_dirty(session: &mut Session) {
        session
            .history
            .edit_figure(0, |f| f.add_dataset("OH").map(|_| ()))
            .unwrap();
        assert!(session.is_dirty());
    }

    #[test]
    fn a_format_1_project_shows_its_image_and_exports_into_its_figure_folder_once_saved() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("old.digiplot");
        std::fs::create_dir(&folder).unwrap();
        RgbaImage::from_raw(8, 6, vec![255u8; 8 * 6 * 4])
            .unwrap()
            .save(folder.join("image.png"))
            .unwrap();
        let v1 = r#"{"format_version": 1, "name": "old", "image_file": "image.png",
                     "image_width": 8, "image_height": 6}"#;
        std::fs::write(folder.join("project.json"), v1).unwrap();

        // Format 1: the image and the Exports are in the Project folder itself.
        let (file, project) = ProjectFile::open(&folder).unwrap();
        let mut session = Session::new(file, project).unwrap();
        assert_eq!(session.image.dimensions(), (8, 6));
        assert_eq!(session.figure_folder(), folder);

        // The user's Save migrates it: the Figure folder is `figures/<slug>/` from then on.
        make_dirty(&mut session);
        let project = session.project().clone();
        session.file.save_checked(&project).unwrap();
        session.saved = project;
        assert!(!session.is_dirty() && !session.is_stale().unwrap());
        let figure_folder = folder.join("figures").join("old");
        assert_eq!(session.figure_folder(), figure_folder);
        assert!(figure_folder.join("image.png").is_file());
        assert_eq!(
            std::fs::read_to_string(folder.join("project.v1.json")).unwrap(),
            v1
        );
    }

    #[test]
    fn a_background_tab_whose_crop_changed_is_framed_again_when_shown() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        tabs.open(project(dir.path(), "a"));
        tabs.open(project(dir.path(), "b"));
        let first = tabs.get(0).unwrap().id;
        // The user zoomed or panned the first tab, which is no longer the shown one.
        tabs.get_mut(0).unwrap().session.as_mut().unwrap().auto_fit = false;
        tabs.frame_when_shown(first);
        let fits = |tabs: &Tabs| tabs.get(0).unwrap().session.as_ref().unwrap().auto_fit;
        assert!(fits(&tabs), "framed again when the user shows it");
        // An unknown tab, or the Start page, is left alone.
        tabs.frame_when_shown(999);
        tabs.new_tab();
        let empty = tabs.active().id;
        tabs.frame_when_shown(empty);
        assert!(tabs.active().is_empty());
    }

    #[test]
    fn a_window_starts_with_one_empty_tab_and_plus_adds_another_and_shows_it() {
        let mut tabs = Tabs::new();
        assert_eq!((tabs.len(), tabs.active_index()), (1, 0));
        assert!(tabs.active().is_empty() && tabs.session().is_none());
        assert_eq!(tabs.active().title(), "New tab");

        let first = tabs.active().id;
        assert_eq!(tabs.new_tab(), 1);
        assert_eq!((tabs.len(), tabs.active_index()), (2, 1));
        assert_ne!(tabs.active().id, first, "ids are never reused");
        assert!(!tabs.activate(1), "already active: no change");
        assert!(!tabs.activate(5), "no such tab: no change");
        assert!(tabs.activate(0));
        assert_eq!(tabs.active().id, first);
    }

    #[test]
    fn opening_from_the_start_page_fills_that_tab_and_elsewhere_adds_a_tab() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        // From the Start page: the same tab holds the Project.
        let first = tabs.active().id;
        assert_eq!(tabs.open(project(dir.path(), "a")), Opened::Filled(0));
        assert_eq!((tabs.len(), tabs.active().id), (1, first));
        assert_eq!(titles(&tabs), ["a"]);

        // From a tab that holds a Project: a new tab, which becomes the active one.
        assert_eq!(tabs.open(project(dir.path(), "b")), Opened::Added(1));
        assert_eq!(tabs.active_index(), 1);
        assert_eq!(titles(&tabs), ["a", "b"]);

        // An empty tab in the background does not take it: only the one you are on.
        tabs.new_tab();
        tabs.activate(0);
        assert_eq!(tabs.open(project(dir.path(), "c")), Opened::Added(3));
        assert_eq!(titles(&tabs), ["a", "b", "New tab", "c"]);
        // On the empty tab: it is filled.
        tabs.activate(2);
        assert_eq!(tabs.open(project(dir.path(), "d")), Opened::Filled(2));
        assert_eq!((tabs.len(), tabs.active_index()), (4, 2));
    }

    #[test]
    fn opening_a_project_that_is_open_switches_to_its_tab_without_loading_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        tabs.open(project(dir.path(), "a"));
        tabs.open(project(dir.path(), "b"));
        make_dirty(tabs.get_mut(0).unwrap().session.as_mut().unwrap());
        assert_eq!(tabs.active_index(), 1);

        let folder = dir.path().join("a.digiplot");
        assert_eq!(tabs.find(&folder), Some(0));
        // Written another way, it is the same folder.
        assert_eq!(tabs.find(&folder.join("..").join("a.digiplot")), Some(0));
        assert_eq!(tabs.find(&dir.path().join("nope.digiplot")), None);

        // Even from a fresh Session of that folder: the tab (and its unsaved changes) is kept.
        let again = {
            let (file, project) = ProjectFile::open(&folder).unwrap();
            Session::new(file, project).unwrap()
        };
        assert_eq!(tabs.open(again), Opened::Switched(0));
        assert_eq!((tabs.len(), tabs.active_index()), (2, 0));
        assert!(
            tabs.get(0).unwrap().is_dirty(),
            "its History was not replaced"
        );
    }

    #[test]
    fn each_tab_keeps_its_own_history_dirty_mark_and_interaction_state() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        tabs.open(project(dir.path(), "a"));
        tabs.open(project(dir.path(), "b"));
        tabs.get_mut(0).unwrap().mode = Mode::Pick;
        make_dirty(tabs.session_mut().unwrap());
        tabs.active_mut().eyedropper = true;
        tabs.active_mut().drag = Drag::Click { start: (1.0, 2.0) };

        assert!(tabs.get(1).unwrap().is_dirty() && !tabs.get(0).unwrap().is_dirty());
        assert!(tabs.session().unwrap().history.can_undo());
        assert!(
            !tabs
                .get(0)
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .history
                .can_undo()
        );

        // Leaving a tab drops what belongs under the pointer, keeps the rest.
        tabs.activate(0);
        let b = tabs.get(1).unwrap();
        assert!(!b.eyedropper && b.drag == Drag::None && b.is_dirty());
        assert_eq!(tabs.active().mode, Mode::Pick);
        assert_eq!(tabs.session().unwrap().figure().datasets.len(), 0);

        // Calibration values typed and not applied stay with their tab across switches.
        let typed = ["1", "2", "3", "4"].map(String::from);
        tabs.active_mut().calibrate.edited(typed.clone());
        tabs.activate(1);
        assert_eq!(tabs.active().calibrate.typed, None);
        tabs.activate(0);
        assert_eq!(tabs.active().calibrate.typed, Some(typed));
    }

    #[test]
    fn what_began_on_a_tab_follows_its_id_not_the_active_tab() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        tabs.open(project(dir.path(), "a"));
        tabs.open(project(dir.path(), "b"));
        tabs.activate(0);
        // A Save or a Trace asks a question on tab `a`, a metadata field is typed on `a` ...
        let a = tabs.active().id;
        assert!(tabs.is_active_id(a));
        // ... and tab `b` is shown before the answer or the focus loss comes.
        tabs.activate(1);
        assert!(
            !tabs.is_active_id(a),
            "text typed on `a` is not written into `b`"
        );
        // The dialog still reaches `a`, not the tab that is shown.
        let reached = tabs.by_id_mut(a).and_then(|t| t.session.as_ref());
        assert_eq!(reached.unwrap().project().name, "a");
        // Once `a` is closed, nothing is left to act on.
        tabs.close(0);
        assert!(tabs.by_id_mut(a).is_none());
        assert!(!tabs.is_active_id(a));
    }

    #[test]
    fn opening_an_open_project_again_reloads_a_clean_tab_whose_file_changed_and_only_shows_the_rest()
     {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        tabs.open(project(dir.path(), "a"));
        tabs.open(project(dir.path(), "b"));
        let a = dir.path().join("a.digiplot");
        let b = dir.path().join("b.digiplot");
        let again = |tabs: &Tabs, folder: &Path| tabs.open_again(folder).map(|r| r.unwrap());

        // Not open: nothing to switch to. Open and unchanged: just shown.
        assert_eq!(again(&tabs, &dir.path().join("nope.digiplot")), None);
        let shown = again(&tabs, &a).unwrap();
        assert_eq!((shown.index, shown.reload), (0, false));
        assert_eq!(shown.id, tabs.get(0).unwrap().id);

        // Another writer changes both folders: the clean tab reloads, the one with unsaved
        // changes is only shown (its edits are kept).
        make_dirty(tabs.get_mut(1).unwrap().session.as_mut().unwrap());
        for folder in [&a, &b] {
            let mut theirs = Project::open(folder).unwrap();
            theirs.figures[0].add_dataset("theirs").unwrap();
            theirs.save(folder).unwrap();
        }
        assert!(again(&tabs, &a).unwrap().reload);
        assert!(!again(&tabs, &b).unwrap().reload);

        // Reading it again puts the Project as it is on disk in that tab and shows the tab.
        let (file, project) = ProjectFile::open(&a).unwrap();
        tabs.reopen(0, Session::new(file, project).unwrap());
        assert_eq!(tabs.active_index(), 0);
        assert_eq!(tabs.session().unwrap().figure().datasets[0].name, "theirs");
        assert!(!again(&tabs, &a).unwrap().reload, "up to date now");
    }

    #[test]
    fn a_clean_project_changed_on_disk_is_stale_and_one_with_unsaved_changes_never_is() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = project(dir.path(), "a");
        let folder = session.folder().to_path_buf();
        assert!(!session.is_stale().unwrap(), "nothing changed");

        // Another writer saves the folder: a clean tab is stale, so opening it again reloads it.
        let mut theirs = Project::open(&folder).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        assert!(session.is_stale().unwrap());

        // With unsaved changes it is only shown, whatever is on disk.
        make_dirty(&mut session);
        assert!(!session.is_stale().unwrap());
    }

    #[test]
    fn the_folder_storage_saves_in_place_until_the_files_change_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = project(dir.path(), "a");
        let folder = session.folder().to_path_buf();
        assert!(FolderStorage::Read(&session.file).can_save_in_place());
        make_dirty(&mut session);
        session.save().unwrap();
        assert!(!session.is_dirty());
        assert!(Project::open(&folder).unwrap().figures[0].datasets.len() == 1);

        let mut theirs = Project::open(&folder).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&folder).unwrap();
        assert!(!FolderStorage::Read(&session.file).can_save_in_place());
        session.name_project("renamed");
        assert!(matches!(session.save(), Err(IoError::ChangedOnDisk(_))));
        // A read-only view writes nothing.
        let project = session.project().clone();
        assert!(
            FolderStorage::Read(&session.file)
                .write_project(&project)
                .is_err()
        );
    }

    #[test]
    fn closing_the_active_tab_activates_the_next_one_else_the_previous_and_never_leaves_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        for name in ["a", "b", "c", "d"] {
            tabs.open(project(dir.path(), name));
        }
        assert_eq!(titles(&tabs), ["a", "b", "c", "d"]);

        // A tab before the active one: the active tab is the same, at a lower index.
        tabs.activate(2);
        assert_eq!(tabs.close(0).unwrap().title(), "a");
        assert_eq!(
            (tabs.active().title(), tabs.active_index()),
            ("c".into(), 1)
        );
        // A tab after it: nothing moves.
        tabs.close(2);
        assert_eq!(
            (tabs.active().title(), tabs.active_index()),
            ("c".into(), 1)
        );
        // The active one: the tab that followed it takes its place.
        tabs.open(project(dir.path(), "e"));
        tabs.activate(1);
        tabs.close(1);
        assert_eq!(
            (tabs.active().title(), tabs.active_index()),
            ("e".into(), 1)
        );
        // The last in the row: the one before.
        tabs.close(1);
        assert_eq!(
            (tabs.active().title(), tabs.active_index()),
            ("b".into(), 0)
        );
        // The only tab: an empty one is left (the Start page).
        let last = tabs.close(0).unwrap();
        assert_eq!(last.title(), "b");
        assert_eq!((tabs.len(), tabs.active_index()), (1, 0));
        assert!(tabs.active().is_empty());
        assert!(tabs.close(7).is_none(), "no such tab");
    }

    #[test]
    fn closing_a_dirty_tab_is_asked_first_and_quitting_asks_about_each_unsaved_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        for name in ["a", "b", "c"] {
            tabs.open(project(dir.path(), name));
        }
        tabs.new_tab();
        assert!(
            tabs.unsaved().is_empty(),
            "nothing to ask: close or quit at once"
        );
        assert!(tabs.get(1).unwrap().unsaved().is_none());

        make_dirty(tabs.get_mut(0).unwrap().session.as_mut().unwrap());
        make_dirty(tabs.get_mut(2).unwrap().session.as_mut().unwrap());
        // Closing one tab asks only about that tab, and only if it is dirty.
        let a = tabs.get(0).unwrap().unsaved().unwrap();
        assert_eq!((a.name.as_str(), a.id), ("a", tabs.get(0).unwrap().id));
        assert!(a.folder.ends_with("a.digiplot"));
        assert!(tabs.get(1).unwrap().unsaved().is_none());

        // Quitting asks about each unsaved Project, in tab order, empty tabs left out.
        let unsaved = tabs.unsaved();
        assert_eq!(
            unsaved.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(),
            ["a", "c"]
        );
        let mut asked = Vec::new();
        assert!(confirm_all(&unsaved, |u| {
            asked.push(u.name.clone());
            true
        }));
        assert_eq!(asked, ["a", "c"], "all agreed: the quit goes on");
        // The first refusal stops the asking and the quit.
        let mut asked = Vec::new();
        assert!(!confirm_all(&unsaved, |u| {
            asked.push(u.name.clone());
            false
        }));
        assert_eq!(asked, ["a"]);
        assert!(
            confirm_all(&[], |_| false),
            "no unsaved Project: nothing to ask"
        );

        // Saved, a tab is clean again and is not asked about.
        {
            let s = tabs.get_mut(0).unwrap().session.as_mut().unwrap();
            let project = s.project().clone();
            s.file.save_checked(&project).unwrap();
            s.saved = project;
        }
        assert_eq!(tabs.unsaved().len(), 1);
    }

    #[test]
    fn the_saved_state_lists_the_folders_in_order_and_the_active_one_without_the_start_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = Tabs::new();
        assert_eq!(tabs.saved_state(), (vec![], None));
        tabs.open(project(dir.path(), "a"));
        tabs.new_tab();
        tabs.open(project(dir.path(), "b"));
        tabs.new_tab();
        let (folders, active) = tabs.saved_state();
        assert_eq!(folders.len(), 2, "the empty tabs are not kept");
        assert!(folders[0].ends_with("a.digiplot") && folders[1].ends_with("b.digiplot"));
        assert_eq!(active, None, "the Start page is active");
        tabs.activate(0);
        assert_eq!(tabs.saved_state().1, Some(folders[0].clone()));
        assert!(folders.iter().all(|f| f.is_absolute()));
    }

    #[test]
    fn restoring_reads_each_project_fresh_from_disk_and_keeps_the_active_tab() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = project(dir.path(), "a");
        let b = project(dir.path(), "b");
        let c = project(dir.path(), "c");
        // `a` was saved with a Dataset, then edited again without saving.
        a.history
            .edit_figure(0, |f| f.add_dataset("saved").map(|_| ()))
            .unwrap();
        let saved = a.project().clone();
        a.file.save_checked(&saved).unwrap();
        make_dirty(&mut a);
        let folders = [&a, &b, &c].map(|s| s.folder().to_path_buf());

        let restored = restore(&folders, Some(&folders[1]), None);
        assert!(restored.skipped.is_empty());
        let tabs = restored.tabs;
        assert_eq!(titles(&tabs), ["a", "b", "c"]);
        assert_eq!(tabs.active_index(), 1);
        // The unsaved Dataset is gone; the saved one is there; no undo history, not dirty.
        let a = tabs.get(0).unwrap().session.as_ref().unwrap();
        assert_eq!(a.figure().datasets.len(), 1);
        assert_eq!(a.figure().datasets[0].name, "saved");
        assert!(!a.is_dirty() && !a.history.can_undo());
        // Every restored tab starts in Navigate mode with a fresh selection.
        assert!(
            tabs.iter()
                .all(|t| t.mode == Mode::Navigate && !t.is_dirty())
        );
    }

    #[test]
    fn the_tabs_kept_in_the_settings_come_back_at_the_next_start_less_a_folder_that_is_gone() {
        use crate::settings::Settings;

        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut tabs = Tabs::new();
        for name in ["a", "b", "c"] {
            tabs.open(project(dir.path(), name));
        }
        tabs.new_tab();
        tabs.activate(1);
        // The window keeps its tabs and the active one in the Settings, which are saved ...
        let mut settings = Settings::default();
        let (folders, active) = tabs.saved_state();
        assert!(settings.set_open_tabs(folders, active));
        settings.save(&config).unwrap();
        // With nothing deleted, the same tab is shown again.
        let saved = Settings::load(&config);
        let all = restore(&saved.open_tabs, saved.active_tab.as_deref(), None);
        assert!(all.skipped.is_empty() && all.tabs.active().title() == "b");
        // ... the folder of the active tab is deleted before the next start ...
        std::fs::remove_dir_all(dir.path().join("b.digiplot")).unwrap();
        let settings = Settings::load(&config);
        let restored = restore(&settings.open_tabs, settings.active_tab.as_deref(), None);
        // ... the others come back in order, the Start page tab does not, and a notice says why.
        assert_eq!(titles(&restored.tabs), ["a", "c"]);
        assert_eq!(restored.tabs.active().title(), "c", "the last tab is shown");
        let notice = skipped_notice(&restored.skipped).unwrap();
        assert!(notice.contains("b.digiplot"), "{notice}");
    }

    #[test]
    fn restoring_skips_a_missing_folder_with_a_notice_and_still_opens_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let a = project(dir.path(), "a");
        let b = project(dir.path(), "b");
        let gone = dir.path().join("gone.digiplot");
        let broken = dir.path().join("broken.digiplot");
        std::fs::create_dir(&broken).unwrap();
        let folders = [
            a.folder().to_path_buf(),
            gone.clone(),
            broken.clone(),
            b.folder().to_path_buf(),
            a.folder().to_path_buf(),
        ];

        let restored = restore(&folders, Some(&gone), None);
        // The missing and the unreadable folders are skipped, a repeated one opens once.
        assert_eq!(titles(&restored.tabs), ["a", "b"]);
        assert_eq!(
            restored
                .skipped
                .iter()
                .map(|s| &s.folder)
                .collect::<Vec<_>>(),
            [&gone, &broken]
        );
        assert!(restored.skipped[0].reason.contains("no longer exists"));
        assert!(restored.skipped[1].reason.contains("project.json"));
        // The saved active tab was skipped: the last tab is shown.
        assert_eq!(restored.tabs.active_index(), 1);
        let notice = skipped_notice(&restored.skipped).unwrap();
        assert!(
            notice.starts_with("2 saved tabs were not reopened")
                && notice.contains("gone.digiplot")
                && notice.contains("no longer exists"),
            "{notice}"
        );
        let one = skipped_notice(&restored.skipped[..1]).unwrap();
        assert!(one.starts_with("1 saved tab was not reopened"), "{one}");
        assert_eq!(skipped_notice(&[]), None);

        // Nothing could be restored: the window starts with its one empty tab.
        let none = restore(&[gone], None, None);
        assert_eq!((none.tabs.len(), none.skipped.len()), (1, 1));
        assert!(none.tabs.active().is_empty());
        assert_eq!(restore(&[], None, None).tabs.len(), 1);
    }

    /// A session of two Figures: the Project "a" with its image, and a second image added
    /// through core's operation (a 20 x 10 image, so the two views differ).
    fn two_figures(parent: &Path) -> Session {
        let mut session = project(parent, "a");
        let image = parent.join("second.png");
        RgbaImage::from_raw(20, 10, vec![200u8; 20 * 10 * 4])
            .unwrap()
            .save(&image)
            .unwrap();
        let current = session.project().clone();
        let figure = session.file.new_figure_from_file(&current, &image).unwrap();
        digiplot_core::add_figure(&mut session.history, figure).unwrap();
        session
    }

    #[test]
    fn switching_figure_keeps_each_figures_view() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        assert_eq!(session.project().figures.len(), 2);
        assert_eq!(session.image.dimensions(), (8, 6));

        // Zoom and pan the first Figure; the user has moved the view (no more auto-fit).
        session.view.set_viewport(400.0, 300.0);
        session.view.fit();
        session.view.zoom_at(10.0, 10.0, 2.0);
        session.view.pan(15.0, -7.0);
        session.auto_fit = false;
        let first = (session.view.zoom(), session.view.offset());

        // The second Figure shows its own image, framed afresh, and is not auto-fit-locked.
        assert!(session.set_active_figure(1).unwrap());
        assert_eq!(session.active_figure, 1);
        assert_eq!(session.figure().slug, "second");
        assert_eq!(session.image.dimensions(), (20, 10));
        assert_eq!(session.view.image().width, 20.0);
        assert!(session.auto_fit);
        session.view.set_viewport(400.0, 300.0);
        session.view.fit();
        session.view.zoom_at(50.0, 50.0, 3.0);
        session.auto_fit = false;
        let second = (session.view.zoom(), session.view.offset());
        assert_ne!(first, second);

        // Back to the first: its image, zoom and pan are as it was left.
        assert!(session.set_active_figure(0).unwrap());
        assert_eq!(session.image.dimensions(), (8, 6));
        assert_eq!((session.view.zoom(), session.view.offset()), first);
        assert!(!session.auto_fit);
        // And the second is as it was left too.
        assert!(session.set_active_figure(1).unwrap());
        assert_eq!((session.view.zoom(), session.view.offset()), second);
        assert_eq!(session.image.dimensions(), (20, 10));

        // The Project is the same one throughout: the tab keeps the Project's name.
        let mut tabs = Tabs::from_sessions(vec![session], None);
        assert_eq!(titles(&tabs), ["a"]);
        assert_eq!(tabs.session().unwrap().figure().slug, "second");
        assert!(tabs.session_mut().unwrap().set_active_figure(0).unwrap());
        assert_eq!(titles(&tabs), ["a"]);
    }

    #[test]
    fn switching_to_the_shown_figure_or_to_none_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        assert!(!session.set_active_figure(0).unwrap());
        assert!(!session.set_active_figure(2).unwrap());
        assert_eq!(session.active_figure, 0);
        assert_eq!(session.image.dimensions(), (8, 6));
    }

    #[test]
    fn a_figure_whose_image_is_gone_is_not_shown_and_nothing_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        let second = session.project().figures[1].clone();
        std::fs::remove_file(session.file.figure_folder(&second).join(&second.image_file)).unwrap();
        assert!(session.set_active_figure(1).is_err());
        // The Figure asked for is not shown: a caller that goes on to select a Dataset of it
        // (the tree) checks this, and must not select one of the Figure still shown.
        assert!(!session.shows_figure(1));
        assert!(session.shows_figure(0));
        assert_eq!(session.active_figure, 0);
        assert_eq!(session.image.dimensions(), (8, 6));
    }

    #[test]
    fn edits_and_exports_follow_the_active_figure() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        session.set_active_figure(1).unwrap();
        let index = session.active_figure;
        session
            .history
            .edit_figure(index, |f| f.add_dataset("OH").map(|_| ()))
            .unwrap();
        assert!(session.project().figures[0].datasets.is_empty());
        assert_eq!(session.figure().datasets.len(), 1);
        assert_eq!(
            session.figure_folder(),
            session.file.folder().join("figures").join("second")
        );
    }

    #[test]
    fn a_figure_that_takes_the_slug_of_a_removed_one_does_not_inherit_its_view() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        // Show the second Figure (8 x 6 -> 20 x 10), zoom it, and go back: it is parked.
        session.set_active_figure(1).unwrap();
        session.view.set_viewport(400.0, 300.0);
        session.view.zoom_at(50.0, 50.0, 3.0);
        session.auto_fit = false;
        let stale_zoom = session.view.zoom();
        session.set_active_figure(0).unwrap();

        // Remove it and add another Figure that takes its slug, with an image of another size.
        let removed = digiplot_core::remove_figure(&mut session.history, 1).unwrap();
        assert_eq!(removed.slug, "second");
        let other = dir.path().join("third.png");
        RgbaImage::from_raw(30, 12, vec![10u8; 30 * 12 * 4])
            .unwrap()
            .save(&other)
            .unwrap();
        let current = session.project().clone();
        let mut figure = session.file.new_figure_from_file(&current, &other).unwrap();
        figure.slug = "second".into();
        std::fs::create_dir_all(session.file.figure_folder(&figure)).unwrap();
        std::fs::copy(
            &other,
            session.file.figure_folder(&figure).join(&figure.image_file),
        )
        .unwrap();
        digiplot_core::add_figure(&mut session.history, figure).unwrap();

        // Its own image and a fresh frame, not the removed Figure's.
        assert!(session.set_active_figure(1).unwrap());
        assert_eq!(session.image.dimensions(), (30, 12));
        assert!(session.auto_fit);
        assert_ne!(session.view.zoom(), stale_zoom);
    }

    #[test]
    fn forgetting_a_figure_drops_what_is_kept_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        session.set_active_figure(1).unwrap();
        session.auto_fit = false;
        session.set_active_figure(0).unwrap();
        session.forget_figure("second");
        // Shown again, it is read afresh: framed, not as it was left.
        session.set_active_figure(1).unwrap();
        assert!(session.auto_fit);
        // The Figure shown is not forgotten by this: it stays where it is.
        session.forget_figure("second");
        assert_eq!(session.image.dimensions(), (20, 10));
    }

    #[test]
    fn undoing_an_add_keeps_the_figure_shown_when_it_is_still_there() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = two_figure_tab(dir.path());
        // A third Figure, C, added last; then the first one, A, is shown.
        let third = dir.path().join("third.png");
        RgbaImage::from_raw(12, 12, vec![7u8; 12 * 12 * 4])
            .unwrap()
            .save(&third)
            .unwrap();
        let s = tabs.session_mut().unwrap();
        let current = s.project().clone();
        let figure = s.file.new_figure_from_file(&current, &third).unwrap();
        digiplot_core::add_figure(&mut s.history, figure).unwrap();
        assert_eq!(s.project().figures.len(), 3);
        // A is shown (the first Figure never left).
        assert_eq!(tabs.session().unwrap().active_figure, 0);

        // Undoing the add of C leaves A shown, not the clamped B.
        let stepped = tabs.active_mut().step_history(true);
        assert!(stepped.done && !stepped.figure_switched && stepped.error.is_none());
        let s = tabs.session().unwrap();
        assert_eq!(s.project().figures.len(), 2);
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (0, "a"));
        assert_eq!(s.image.dimensions(), (8, 6));

        // Redoing it shows C again (it is the Figure the step changed and it is back).
        let stepped = tabs.active_mut().step_history(false);
        assert!(stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (2, "third"));
        // With B shown, an undo of the add of C leaves B shown too (not the last Figure).
        assert!(tabs.active_mut().show_figure(1).unwrap());
        let stepped = tabs.active_mut().step_history(true);
        assert!(stepped.done && !stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (1, "second"));
    }

    /// A tab on two Figures, the first one shown.
    fn two_figure_tab(parent: &Path) -> Tabs {
        Tabs::from_sessions(vec![two_figures(parent)], None)
    }

    fn add_dataset(tabs: &mut Tabs, figure: usize, name: &str) {
        tabs.session_mut()
            .unwrap()
            .history
            .edit_figure(figure, |f| f.add_dataset(name).map(|_| ()))
            .unwrap();
    }

    #[test]
    fn undo_switches_to_the_figure_the_step_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = two_figure_tab(dir.path());
        // The second Figure was edited while the first one is shown (an agent, or an earlier
        // visit): undoing that step shows the second Figure, with a fresh selection.
        add_dataset(&mut tabs, 1, "OH");
        add_dataset(&mut tabs, 0, "H2");
        tabs.active_mut().selection.active = Some(0);
        assert_eq!(tabs.session().unwrap().active_figure, 0);

        // The last step changed Figure 0, which is the one shown: no switch.
        let stepped = tabs.active_mut().step_history(true);
        assert!(stepped.done && !stepped.figure_switched && stepped.error.is_none());
        assert_eq!(tabs.session().unwrap().active_figure, 0);
        assert!(tabs.session().unwrap().figure().datasets.is_empty());

        // The step before changed Figure 1: it is shown first.
        let stepped = tabs.active_mut().step_history(true);
        assert!(stepped.done && stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (1, "second"));
        assert_eq!(s.image.dimensions(), (20, 10));
        assert!(s.figure().datasets.is_empty());
        assert_eq!(tabs.active().selection.active, None);

        // Redo goes back to Figure 1's step (already shown), then to Figure 0's, switching back.
        let stepped = tabs.active_mut().step_history(false);
        assert!(stepped.done && !stepped.figure_switched);
        assert_eq!(tabs.session().unwrap().figure().datasets.len(), 1);
        let stepped = tabs.active_mut().step_history(false);
        assert!(stepped.done && stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.image.dimensions()), (0, (8, 6)));
        assert_eq!(s.figure().datasets.len(), 1);

        // Nothing more to redo: nothing changes.
        let stepped = tabs.active_mut().step_history(false);
        assert!(!stepped.done && !stepped.figure_switched);
        assert_eq!(tabs.session().unwrap().active_figure, 0);
    }

    #[test]
    fn an_undone_add_and_a_removed_figure_keep_the_active_figure_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = two_figure_tab(dir.path());
        // The added Figure is shown; undoing its add leaves the first one, not a gone index.
        assert!(tabs.active_mut().show_figure(1).unwrap());
        let stepped = tabs.active_mut().step_history(true);
        assert!(stepped.done && stepped.figure_switched && stepped.error.is_none());
        let s = tabs.session().unwrap();
        assert_eq!(s.project().figures.len(), 1);
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (0, "a"));
        assert_eq!(s.image.dimensions(), (8, 6));
        assert!(s.shows_figure(0));

        // Redoing the add shows the Figure again.
        let stepped = tabs.active_mut().step_history(false);
        assert!(stepped.done && stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.image.dimensions()), (1, (20, 10)));

        // Removing the Figure shown (what the Remove button does: show another one first) and
        // undoing the removal brings it back, shown.
        let tab = tabs.active_mut();
        assert!(tab.show_figure(0).unwrap());
        let s = tab.session.as_mut().unwrap();
        digiplot_core::remove_figure(&mut s.history, 1).unwrap();
        s.forget_figure("second");
        assert!(!s.resync(None).changed);
        assert_eq!(s.active_figure, 0);
        let stepped = tab.step_history(true);
        assert!(stepped.done && stepped.figure_switched);
        let s = tabs.session().unwrap();
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (1, "second"));
        assert_eq!(s.image.dimensions(), (20, 10));
    }

    #[test]
    fn removing_a_figure_before_the_shown_one_moves_its_index_not_the_figure() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = two_figure_tab(dir.path());
        let tab = tabs.active_mut();
        assert!(tab.show_figure(1).unwrap());
        // Zoom the second Figure; removing the first one makes it Figure 0 of the Project.
        let s = tab.session.as_mut().unwrap();
        s.view.set_viewport(400.0, 300.0);
        s.view.zoom_at(50.0, 50.0, 3.0);
        s.auto_fit = false;
        let zoom = s.view.zoom();
        digiplot_core::remove_figure(&mut s.history, 0).unwrap();
        s.forget_figure("a");
        let resynced = s.resync(None);
        assert!(!resynced.changed && resynced.error.is_none());
        assert_eq!((s.active_figure, s.figure().slug.as_str()), (0, "second"));
        assert_eq!(s.view.zoom(), zoom);
        assert!(s.shows_figure(0));
    }

    #[test]
    fn a_figure_that_cannot_be_read_is_skipped_for_the_next_and_the_index_stays_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let mut tabs = two_figure_tab(dir.path());
        let tab = tabs.active_mut();
        assert!(tab.show_figure(1).unwrap());
        let s = tab.session.as_mut().unwrap();
        // Undo the add while the second Figure is shown, with the first one's image gone: no
        // Figure can be shown, but the index is inside the Project.
        let first = s.project().figures[0].clone();
        std::fs::remove_file(s.file.figure_folder(&first).join(&first.image_file)).unwrap();
        assert!(s.history.undo());
        let resynced = s.resync(Some(0));
        assert!(!resynced.changed && resynced.error.is_some());
        assert_eq!(s.project().figures.len(), 1);
        assert_eq!(s.active_figure, 0);
        let _ = s.figure();
    }

    #[test]
    fn a_save_makes_the_history_forget_the_steps_that_need_a_deleted_figure() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = two_figures(dir.path());
        digiplot_core::remove_figure(&mut session.history, 1).unwrap();
        session.forget_figure("second");
        session.resync(None);
        let project = session.project().clone();
        session.file.save_checked(&project).unwrap();
        session.saved_as(project);
        assert!(!session.is_dirty());
        // The folder of the removed Figure is gone: nothing can bring it back.
        assert!(!session.history.can_undo());
        assert_eq!(session.project().figures.len(), 1);
        assert!(session.file.has_images(session.project()));
    }

    /// A Draft named `name`, made as a new Project is (ADR 0009): in the drafts directory under
    /// `config`, which the Tabs are told of.
    fn draft(config: &Path, name: &str) -> Session {
        let source = config.join("sources");
        std::fs::create_dir_all(&source).unwrap();
        let image = source.join(format!("{name}.png"));
        RgbaImage::from_raw(8, 6, vec![255u8; 8 * 6 * 4])
            .unwrap()
            .save(&image)
            .unwrap();
        let drafts = crate::settings::drafts_dir(config);
        let (file, project) = ProjectFile::create_available(&image, &drafts).unwrap();
        Session::new(file, project).unwrap()
    }

    fn tabs_with_drafts(config: &Path) -> Tabs {
        let mut tabs = Tabs::new();
        tabs.set_drafts_dir(Some(crate::settings::drafts_dir(config)));
        tabs
    }

    #[test]
    fn draft_closing_a_draft_asks_save_keep_or_discard_and_a_saved_project_asks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut tabs = tabs_with_drafts(&config);
        tabs.open(draft(&config, "fig"));
        tabs.open(project(dir.path(), "saved"));
        tabs.open(project(dir.path(), "edited"));
        make_dirty(tabs.get_mut(2).unwrap().session.as_mut().unwrap());
        tabs.new_tab();

        // A Draft asks even when nothing changed since its last write; a saved Project asks
        // only for changes not saved; the Start page nothing.
        let CloseAsk::Draft(asked) = tabs.close_ask(0) else {
            panic!("a Draft asks Save, Keep draft or Discard");
        };
        assert_eq!(asked.name, "fig");
        assert!(tabs.is_draft(&asked.folder));
        assert_eq!(tabs.close_ask(1), CloseAsk::Nothing);
        assert!(matches!(tabs.close_ask(2), CloseAsk::Discard(_)));
        assert_eq!(tabs.close_ask(3), CloseAsk::Nothing);
        assert_eq!(tabs.close_ask(9), CloseAsk::Nothing);

        // Quitting asks about the Drafts apart from the saved Projects with changes.
        assert_eq!(
            tabs.drafts().iter().map(|u| u.id).collect::<Vec<_>>(),
            [asked.id]
        );
        let unsaved = tabs.unsaved();
        assert_eq!(unsaved.len(), 1);
        assert_eq!(unsaved[0].name, "edited");

        // Without a drafts directory nothing is a Draft.
        tabs.set_drafts_dir(None);
        assert_eq!(tabs.close_ask(0), CloseAsk::Nothing);
        assert!(tabs.drafts().is_empty());
    }

    #[test]
    fn draft_a_draft_is_written_after_each_change_and_a_saved_project_never_is() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut tabs = tabs_with_drafts(&config);
        tabs.open(draft(&config, "fig"));
        tabs.open(project(dir.path(), "saved"));
        let (draft_id, saved_id) = (tabs.get(0).unwrap().id, tabs.get(1).unwrap().id);
        assert!(tabs.drafts_to_write().is_empty(), "nothing changed yet");

        // An edit of each: only the Draft is due.
        for tab in 0..2 {
            make_dirty(tabs.get_mut(tab).unwrap().session.as_mut().unwrap());
        }
        assert_eq!(tabs.drafts_to_write(), [draft_id]);
        assert!(!tabs.drafts_to_write().contains(&saved_id));

        // A drag in progress delays the write to its end.
        tabs.get_mut(0).unwrap().drag = Drag::Pan {
            button: 1,
            start: (0.0, 0.0),
            last: (0.0, 0.0),
            moved: false,
        };
        assert!(tabs.drafts_to_write().is_empty());
        tabs.get_mut(0).unwrap().drag = Drag::None;
        assert_eq!(tabs.drafts_to_write(), [draft_id]);

        // The write puts the change in the folder, and the Draft is not unsaved any more.
        let s = tabs.get_mut(0).unwrap().session.as_mut().unwrap();
        s.autosave().unwrap();
        assert!(!s.is_dirty());
        assert_eq!(&Project::open(s.folder()).unwrap(), s.project());
        assert!(tabs.drafts_to_write().is_empty());
        // The saved Project's file is as it was: it is saved by Save only.
        let other = tabs.get(1).unwrap().session.as_ref().unwrap();
        assert!(
            Project::open(other.folder()).unwrap().figures[0]
                .datasets
                .is_empty()
        );

        // Every History step is a change to write: an undo, then a redo.
        let s = tabs.get_mut(0).unwrap().session.as_mut().unwrap();
        assert!(s.history.undo());
        assert!(s.autosave_due());
        s.autosave().unwrap();
        assert!(
            Project::open(s.folder()).unwrap().figures[0]
                .datasets
                .is_empty()
        );
        assert!(s.history.redo());
        assert!(s.autosave_due());
        s.autosave().unwrap();
        assert_eq!(&Project::open(s.folder()).unwrap(), s.project());
    }

    #[test]
    fn draft_a_failed_autosave_is_not_tried_again_until_the_project_changes() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut session = draft(&config, "fig");
        make_dirty(&mut session);
        // Another writer changes the files: the guard refuses, as for a Save.
        let mut theirs = Project::open(session.folder()).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(session.folder()).unwrap();
        assert!(session.autosave_due());
        assert!(matches!(session.autosave(), Err(IoError::ChangedOnDisk(_))));
        assert!(session.is_dirty(), "the change is still unwritten");
        assert!(!session.autosave_due(), "no retry on every refresh");
        assert_eq!(&Project::open(session.folder()).unwrap(), &theirs);

        // Another change is another chance.
        session
            .history
            .edit_figure(0, |f| f.add_dataset("H2").map(|_| ()))
            .unwrap();
        assert!(session.autosave_due());
    }

    #[test]
    fn draft_the_first_save_moves_the_folder_and_the_tab_the_guard_and_the_recent_follow() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut tabs = tabs_with_drafts(&config);
        let mut session = draft(&config, "pasted");
        make_dirty(&mut session);
        let from = session.folder().to_path_buf();
        let to = dir.path().join("papers").join("kept.digiplot");
        tabs.open(session);
        assert!(tabs.is_draft(&from));

        let s = tabs.session_mut().unwrap();
        let done = s.save_draft_as(&to, "kept", false).unwrap();
        assert!(done.saved.is_ok(), "{:?}", done.saved);
        assert!(!from.exists(), "the Draft folder is gone");

        // The tab: now a saved Project of that name in that folder, with no unsaved change.
        assert_eq!(s.folder(), to);
        assert_eq!(s.project().name, "kept");
        assert!(!s.is_dirty());
        assert_eq!(Project::open(&to).unwrap().name, "kept");
        assert!(!tabs.is_draft(&to));
        assert_eq!(tabs.close_ask(0), CloseAsk::Nothing);
        assert!(tabs.drafts_to_write().is_empty());
        assert_eq!(tabs.find(&to), Some(0));
        assert_eq!(tabs.find(&from), None);
        assert_eq!(tabs.saved_state().0, [absolute(&to)]);

        // The file guard follows: a save in the new folder goes through, and a change by another
        // writer there is still refused.
        let s = tabs.session_mut().unwrap();
        s.history
            .edit_figure(0, |f| f.add_dataset("H2").map(|_| ()))
            .unwrap();
        let project = s.project().clone();
        s.file.save_checked(&project).unwrap();
        let mut theirs = Project::open(&to).unwrap();
        theirs.figures[0].add_dataset("theirs").unwrap();
        theirs.save(&to).unwrap();
        assert!(matches!(
            s.file.save_checked(&project),
            Err(IoError::ChangedOnDisk(_))
        ));
    }

    #[test]
    fn draft_the_first_save_into_a_taken_name_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut session = draft(&config, "pasted");
        make_dirty(&mut session);
        let from = session.folder().to_path_buf();
        let taken = dir.path().join("taken.digiplot");
        std::fs::create_dir(&taken).unwrap();
        let err = session.save_draft_as(&taken, "taken", false).unwrap_err();
        assert!(matches!(err, IoError::FolderExists(_)), "{err}");
        assert_eq!(session.folder(), from);
        assert_eq!(session.project().name, "pasted");
        assert!(session.is_dirty(), "the changes are still to be written");
        session.autosave().unwrap();
        assert_eq!(&Project::open(&from).unwrap(), session.project());
    }

    #[test]
    fn draft_the_first_save_makes_the_history_forget_the_steps_that_need_a_deleted_figure() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let mut session = draft(&config, "fig");
        // Add a Figure and remove it: its folder stays while the Draft is only autosaved, so
        // the removal can be undone...
        let image = dir.path().join("second.png");
        RgbaImage::from_raw(4, 4, vec![255u8; 64])
            .unwrap()
            .save(&image)
            .unwrap();
        let current = session.project().clone();
        let figure = session.file.new_figure_from_file(&current, &image).unwrap();
        digiplot_core::add_figure(&mut session.history, figure).unwrap();
        session.autosave().unwrap();
        digiplot_core::remove_figure(&mut session.history, 1).unwrap();
        session.autosave().unwrap();
        assert!(session.history.can_undo());
        assert!(
            session
                .file
                .has_images(&digiplot_core::Project::open(session.folder()).unwrap())
        );
        // ...until the first Save deletes the folder and prunes what needs it.
        let to = dir.path().join("kept.digiplot");
        let done = session.save_draft_as(&to, "kept", false).unwrap();
        assert!(done.saved.is_ok());
        assert!(!session.history.can_redo());
        assert!(session.file.has_images(session.project()));
        assert_eq!(session.project().figures.len(), 1);
    }

    #[test]
    fn draft_recent_projects_mark_drafts_and_a_draft_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let drafts = crate::settings::drafts_dir(&config);
        let session = draft(&config, "fig");
        let draft_folder = session.folder().to_path_buf();
        let saved_folder = project(dir.path(), "saved").folder().to_path_buf();

        let marked = recent_title(&draft_folder, Some(&drafts));
        assert!(marked.starts_with("fig.digiplot  (Draft: "), "{marked}");
        assert!(marked.contains(&draft_folder.display().to_string()));
        let plain = recent_title(&saved_folder, Some(&drafts));
        assert!(!plain.contains("Draft"), "{plain}");
        assert!(plain.starts_with("saved.digiplot  ("), "{plain}");
        assert!(!recent_title(&draft_folder, None).contains("Draft"));

        // Reopening: the tabs of the last run bring a Draft back as it was written, and the
        // Tabs that hold it know it is one.
        drop(session);
        let restored = restore(std::slice::from_ref(&draft_folder), None, Some(&drafts));
        assert!(restored.skipped.is_empty());
        let mut tabs = restored.tabs;
        tabs.set_drafts_dir(Some(drafts));
        assert_eq!(tabs.session().unwrap().project().name, "fig");
        assert!(matches!(tabs.close_ask(0), CloseAsk::Draft(_)));
    }

    #[test]
    fn draft_a_name_taken_in_the_drafts_directory_gets_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let first = draft(&config, "fig");
        let second = draft(&config, "fig");
        let third = draft(&config, "fig");
        let names: Vec<_> = [&first, &second, &third]
            .iter()
            .map(|s| {
                s.folder()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["fig.digiplot", "fig-2.digiplot", "fig-3.digiplot"]);
    }

    #[test]
    fn draft_the_save_dialog_name_becomes_a_digiplot_folder_and_the_project_name() {
        let target = |name: &str| project_target(&Path::new("papers").join(name));
        let kept = (
            Path::new("papers").join("kept.digiplot"),
            "kept".to_string(),
        );
        assert_eq!(target("kept"), Some(kept.clone()));
        assert_eq!(target("kept.digiplot"), Some(kept.clone()));
        assert_eq!(target("kept.DIGIPLOT"), Some(kept));
        // Another extension is part of the name.
        assert_eq!(
            target("Fig 2.1"),
            Some((
                Path::new("papers").join("Fig 2.1.digiplot"),
                "Fig 2.1".to_string()
            ))
        );
        assert_eq!(target(".digiplot"), None);
        assert_eq!(project_target(Path::new("")), None);
    }

    #[test]
    fn draft_only_a_draft_owns_the_figure_folders_an_autosave_kept_after_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let drafts = crate::settings::drafts_dir(&config);
        let image = dir.path().join("second.png");
        RgbaImage::from_raw(4, 4, vec![255u8; 64])
            .unwrap()
            .save(&image)
            .unwrap();

        // A Draft: add a Figure, autosave, remove it, autosave (its folder stays), then restart.
        let mut session = draft(&config, "fig");
        let current = session.project().clone();
        let figure = session.file.new_figure_from_file(&current, &image).unwrap();
        digiplot_core::add_figure(&mut session.history, figure).unwrap();
        session.autosave().unwrap();
        digiplot_core::remove_figure(&mut session.history, 1).unwrap();
        session.autosave().unwrap();
        let draft_folder = session.folder().to_path_buf();
        let kept = draft_folder.join("figures").join("second");
        assert!(kept.is_dir());
        drop(session);
        let restored = restore(std::slice::from_ref(&draft_folder), None, Some(&drafts));
        let mut tabs = restored.tabs;
        let s = tabs.session_mut().unwrap();
        let project = s.project().clone();
        s.file.save_checked(&project).unwrap();
        assert!(
            !kept.exists(),
            "the reopened Draft deletes it at its next Save"
        );

        // The same folder shape in a Project that is not a Draft is not deleted: it may be a
        // Figure another writer just added.
        let saved = project_with_unlisted_folder(dir.path());
        let (mut file, project) = open_project(&saved.0, Some(&drafts)).unwrap();
        file.save_checked(&project).unwrap();
        assert!(saved.1.join("image.png").is_file());
        let restored = restore(std::slice::from_ref(&saved.0), None, Some(&drafts));
        let s = restored.tabs.session().unwrap().project().clone();
        let mut tabs = restored.tabs;
        tabs.session_mut().unwrap().file.save_checked(&s).unwrap();
        assert!(saved.1.join("image.png").is_file());
    }

    /// A Project folder (not a Draft) with a Figure folder, holding an image, that it does not
    /// list: the Project folder and that folder.
    fn project_with_unlisted_folder(parent: &Path) -> (PathBuf, PathBuf) {
        let session = project(parent, "plain");
        let folder = session.folder().to_path_buf();
        let theirs = folder.join("figures").join("theirs");
        std::fs::create_dir_all(&theirs).unwrap();
        RgbaImage::from_raw(4, 4, vec![255u8; 64])
            .unwrap()
            .save(theirs.join("image.png"))
            .unwrap();
        (folder, theirs)
    }
}
