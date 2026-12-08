//! The window's tabs: each tab is one open Project with its own History, Save state (dirty mark),
//! view and interaction state, or the Start page when it holds no Project. Pure Rust, no Slint, so
//! it is unit-tested: where an opened Project goes (fills the empty tab you are on, else a new
//! tab, or switches to the tab that already holds it), which tab stays active after a close, what
//! closing or quitting must ask, and how the tabs saved in the Settings come back.
//!
//! `main.rs` wires this to the window; `control.rs` drives the active tab for an agent (Live
//! mode). A change to the list of tabs or to the active tab is not saved here: the App keeps the
//! Settings in step (see `App::persist_tabs`).

use std::path::{Path, PathBuf};

use digiplot_core::{
    CropRegion, DetectedAxes, Figure, History, IoError, Project, ProjectFile, StepReport,
};

use crate::state::{Calibrate, Drag, Mode, Selection};
use crate::view::View;

/// An open Project: its folder (with the stamp of `project.json` as last read or written, for
/// the two-writer guard), its History, the state last saved, the Figure shown (its image, view and
/// edits) and the view of that image.
pub struct Session {
    pub file: ProjectFile,
    pub history: History,
    pub saved: Project,
    /// Index of the Figure the tab shows and edits (see [`Session::set_active_figure`]). The
    /// fields below, from `view` to `axes`, belong to that Figure.
    pub active_figure: usize,
    pub view: View,
    /// Re-fit whenever the canvas is resized, until the user zooms or pans. The canvas goes
    /// through transient sizes while the window opens, so one fit at load time is not enough.
    pub auto_fit: bool,
    /// The full source image, kept to compute the Image colours.
    pub image: digiplot_core::RgbaImage,
    /// Image colours of the Crop region in `colours_for` (see `App::refresh_colours`).
    pub image_colours: Vec<[u8; 3]>,
    /// The Crop region `image_colours` was computed for; `None` until first computed.
    pub colours_for: Option<Option<CropRegion>>,
    /// Axis detection of the image within the Crop region it was run for: computed at the first
    /// Calibration click, and again only when the Crop region changed (see `App::axes`).
    pub axes: Option<(Option<CropRegion>, DetectedAxes)>,
    /// What identifies the Figure whose state the fields above hold (see [`FigureKey`]).
    shown: FigureKey,
    /// What the Figures that are not the shown one keep of the fields above (their view, so its
    /// zoom and pan come back, and the image read for them). A Figure never shown has no entry.
    /// An entry is reused only for a Figure with the same [`FigureKey`], and dropped by
    /// [`Session::forget_figure`].
    parked: Vec<(FigureKey, FigureState)>,
}

/// What [`Session::resync`] did.
#[derive(Debug)]
pub struct Resynced {
    /// Another Figure is shown than before: its image is in the Session, and what belongs to the
    /// Figure shown (selection, Calibration run) starts afresh (see [`Tab::figure_switched`]).
    pub changed: bool,
    /// Why the Figure asked for could not be shown (its image cannot be read), if it could not.
    pub error: Option<IoError>,
}

/// What a parked [`FigureState`] was read for: the Figure's slug and image (its file name and
/// pixel size, and the length and modification time of the image copy on disk). A Figure that
/// takes the slug of one removed has another key unless its image is the same file, so it never
/// inherits that Figure's view and image.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FigureKey {
    slug: String,
    image_file: String,
    width: u32,
    height: u32,
    /// Length and modification time of the image copy; none if it cannot be read.
    stamp: Option<(u64, Option<std::time::SystemTime>)>,
}

impl FigureKey {
    /// True if `figure` is the Figure this key was read for, by slug, image file and pixel size
    /// (not the stamp of the copy on disk, which a Save may change under a Figure that is shown).
    fn is_figure_of(&self, figure: &Figure) -> bool {
        self.slug == figure.slug
            && self.image_file == figure.image_file
            && self.width == figure.image_width
            && self.height == figure.image_height
    }

    fn of(figure: &Figure, folder: &Path) -> Self {
        let stamp = std::fs::metadata(figure.image_path(folder))
            .ok()
            .map(|m| (m.len(), m.modified().ok()));
        Self {
            slug: figure.slug.clone(),
            image_file: figure.image_file.clone(),
            width: figure.image_width,
            height: figure.image_height,
            stamp,
        }
    }
}

/// The per-Figure state of a [`Session`] while its Figure is not the shown one.
struct FigureState {
    view: View,
    auto_fit: bool,
    image: digiplot_core::RgbaImage,
    image_colours: Vec<[u8; 3]>,
    colours_for: Option<Option<CropRegion>>,
    axes: Option<(Option<CropRegion>, DetectedAxes)>,
}

impl Session {
    /// A Project as opened or created, with the image of its first Figure decoded.
    pub fn new(file: ProjectFile, project: Project) -> Result<Self, IoError> {
        let active_figure = 0;
        let figure = &project.figures[active_figure];
        let folder = file.figure_folder(figure);
        let shown = FigureKey::of(figure, &folder);
        let image = figure.load_image(&folder)?.to_rgba8();
        let (w, h) = image.dimensions();
        Ok(Self {
            file,
            history: History::new(project.clone()),
            saved: project,
            active_figure,
            view: View::new(f64::from(w), f64::from(h)),
            auto_fit: true,
            image,
            image_colours: Vec::new(),
            colours_for: None,
            axes: None,
            shown,
            parked: Vec::new(),
        })
    }

    /// True if Figure `index` of the Project is the one shown.
    pub fn shows_figure(&self, index: usize) -> bool {
        self.active_figure == index
            && self
                .history
                .project()
                .figures
                .get(index)
                .is_some_and(|f| self.shown.is_figure_of(f))
    }

    /// Drop what is kept for the Figure with `slug` while it is not shown (its view and image):
    /// to call when that Figure is removed, or its add undone, so a Figure that later takes the
    /// slug starts afresh. (A kept entry is checked against the Figure's image before it is
    /// reused, so this is a release of memory and a second guard, not the only one.)
    pub fn forget_figure(&mut self, slug: &str) {
        self.parked.retain(|(key, _)| key.slug != slug);
    }

    /// Show and edit the Figure at `index`: the shown Figure's view (zoom, pan, framing) and
    /// image are kept for when it is shown again, and the Figure's own come back (a Figure not
    /// shown before is read from its folder and framed). True if the Figure changed; false for
    /// the Figure already shown (the index it has now becomes the active one, as after a Figure
    /// before it was removed) and for an index that names none. On an error (its image cannot
    /// be read) nothing changes.
    pub fn set_active_figure(&mut self, index: usize) -> Result<bool, IoError> {
        let project = self.history.project();
        let Some(target) = project.figures.get(index) else {
            return Ok(false);
        };
        if self.shown.is_figure_of(target) {
            self.active_figure = index;
            return Ok(false);
        }
        let folder = self.file.figure_folder(target);
        let target_key = FigureKey::of(target, &folder);
        let incoming = match self.parked.iter().position(|(key, _)| *key == target_key) {
            Some(i) => self.parked.remove(i).1,
            None => {
                let image = target.load_image(&folder)?.to_rgba8();
                let (w, h) = image.dimensions();
                FigureState {
                    view: View::new(f64::from(w), f64::from(h)),
                    auto_fit: true,
                    image,
                    image_colours: Vec::new(),
                    colours_for: None,
                    axes: None,
                }
            }
        };
        let outgoing = FigureState {
            view: std::mem::replace(&mut self.view, incoming.view),
            auto_fit: std::mem::replace(&mut self.auto_fit, incoming.auto_fit),
            image: std::mem::replace(&mut self.image, incoming.image),
            image_colours: std::mem::replace(&mut self.image_colours, incoming.image_colours),
            colours_for: std::mem::replace(&mut self.colours_for, incoming.colours_for),
            axes: std::mem::replace(&mut self.axes, incoming.axes),
        };
        // What was shown is kept under the key it was read for (not the Project's Figure at the
        // old index, which an undo may have changed), replacing an older entry of that slug.
        let left = std::mem::replace(&mut self.shown, target_key);
        self.parked.retain(|(key, _)| key.slug != left.slug);
        self.parked.push((left, outgoing));
        self.active_figure = index;
        self.history.end_run();
        self.forget_gone_figures();
        Ok(true)
    }

    /// Drop what is kept for Figures the Project no longer has (a removed one, an add that was
    /// undone), through [`Session::forget_figure`].
    fn forget_gone_figures(&mut self) {
        let gone: Vec<String> = self
            .parked
            .iter()
            .map(|(key, _)| key.slug.as_str())
            .filter(|slug| {
                self.history
                    .project()
                    .figures
                    .iter()
                    .all(|f| f.slug != *slug)
            })
            .map(str::to_string)
            .collect();
        for slug in gone {
            self.forget_figure(&slug);
        }
    }

    /// After a change that may have changed the list of Figures (a Figure added or removed, an
    /// undo or a redo of either): put the Session on the Figure it should show, and keep
    /// `active_figure` inside the Project. `prefer` is the Figure to show (an undo's changed
    /// Figure, clamped to the Figures there are); without it the Figure shown stays shown (at the
    /// index it has now), or, if it is gone, the one at the same place. A Figure whose image
    /// cannot be read is skipped for the next one, with the reason in the result.
    pub fn resync(&mut self, prefer: Option<usize>) -> Resynced {
        let project = self.history.project();
        let last = project.figures.len().saturating_sub(1);
        let here = project
            .figures
            .iter()
            .position(|f| self.shown.is_figure_of(f));
        let target = prefer
            .map(|i| i.min(last))
            .or(here)
            .unwrap_or(self.active_figure.min(last));
        let mut error = None;
        for index in std::iter::once(target).chain(here).chain(0..=last) {
            match self.set_active_figure(index) {
                Ok(changed) => {
                    // The Figure shown may be one that was parked: nothing kept for what is gone.
                    self.forget_gone_figures();
                    return Resynced { changed, error };
                }
                Err(e) => error = error.or(Some(e)),
            }
        }
        // No Figure could be shown: keep what is shown, but inside the Project.
        self.active_figure = self.active_figure.min(last);
        Resynced {
            changed: false,
            error,
        }
    }

    /// [`Session::resync`] after an undo or a redo that reported `report`, when the Project had
    /// `figures_before` Figures before the step. A step that left fewer Figures (an add undone, a
    /// remove redone) changed a Figure that is gone: its index would only be clamped onto
    /// another Figure, so the Figure shown stays shown when it is still there.
    pub fn follow_step(&mut self, report: StepReport, figures_before: usize) -> Resynced {
        let gone = self.history.project().figures.len() < figures_before;
        self.resync(report.figure.filter(|_| !gone))
    }

    /// The Project was saved as `project`: it is the state last saved. The Save deleted the
    /// folders of the Figures it no longer lists, so the History forgets the steps that would
    /// bring one back (see [`History::prune`]).
    pub fn saved_as(&mut self, project: Project) {
        let file = &self.file;
        self.history.prune(|p| file.has_images(p));
        self.saved = project;
    }

    pub fn folder(&self) -> &Path {
        self.file.folder()
    }

    pub fn project(&self) -> &Project {
        self.history.project()
    }

    /// The Figure the tab shows and edits (see [`Session::active_figure`]).
    pub fn figure(&self) -> &Figure {
        &self.history.project().figures[self.active_figure]
    }

    /// The folder of the Figure the tab shows: where its image copy is and its Exports go
    /// (`figures/<slug>/`, or the Project folder until a save migrates a format-1 folder).
    pub fn figure_folder(&self) -> PathBuf {
        self.file.figure_folder(self.figure())
    }

    pub fn is_dirty(&self) -> bool {
        self.history.project() != &self.saved
    }

    /// Opening this Project again should reload it: it has no unsaved changes and `project.json`
    /// changed on disk since it was read or saved (another writer). With unsaved changes, or
    /// nothing changed, opening it again just shows it.
    pub fn is_stale(&self) -> Result<bool, IoError> {
        Ok(!self.is_dirty() && self.file.changed_on_disk()?)
    }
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
    /// The Calibration run in progress and the selected Calibration cross.
    pub calibrate: Calibrate,
    /// The eyedropper is armed: the next click on the canvas reads a colour from the image. The
    /// mode is unchanged, so it is the one the click returns to.
    pub eyedropper: bool,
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
            calibrate: Calibrate::default(),
            eyedropper: false,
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
        let s = self.session.as_ref().filter(|s| s.is_dirty())?;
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
        let crop = s.figure().crop;
        let figures_before = s.project().figures.len();
        let report = if back {
            s.history.undo_step()
        } else {
            s.history.redo_step()
        };
        let Some(report) = report else {
            return out;
        };
        out.done = true;
        let resynced = s.follow_step(report, figures_before);
        out.error = resynced.error.map(|e| e.to_string());
        out.figure_switched = resynced.changed;
        if resynced.changed {
            self.figure_switched();
        } else {
            out.crop_changed = s.figure().crop != crop;
            // Indexes may now name other Points: drop the selected one.
            self.selection.point = None;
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

    /// The tabs with unsaved changes, in tab order.
    pub fn unsaved(&self) -> Vec<Unsaved> {
        self.tabs.iter().filter_map(Tab::unsaved).collect()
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
pub fn restore(folders: &[PathBuf], active: Option<&Path>) -> Restored {
    let mut sessions: Vec<Session> = Vec::new();
    let mut skipped = Vec::new();
    for folder in folders {
        if sessions.iter().any(|s| same_folder(s.folder(), folder)) {
            continue;
        }
        match read_session(folder) {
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

fn read_session(folder: &Path) -> Result<Session, String> {
    if !folder.is_dir() {
        return Err("the folder no longer exists".into());
    }
    let (file, project) = ProjectFile::open(folder).map_err(|e| e.to_string())?;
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

        let restored = restore(&folders, Some(&folders[1]));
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
        let all = restore(&saved.open_tabs, saved.active_tab.as_deref());
        assert!(all.skipped.is_empty() && all.tabs.active().title() == "b");
        // ... the folder of the active tab is deleted before the next start ...
        std::fs::remove_dir_all(dir.path().join("b.digiplot")).unwrap();
        let settings = Settings::load(&config);
        let restored = restore(&settings.open_tabs, settings.active_tab.as_deref());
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

        let restored = restore(&folders, Some(&gone));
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
        let none = restore(&[gone], None);
        assert_eq!((none.tabs.len(), none.skipped.len()), (1, 1));
        assert!(none.tabs.active().is_empty());
        assert_eq!(restore(&[], None).tabs.len(), 1);
    }

    #[test]
    fn a_session_shows_its_active_figure_which_is_the_first_one_for_now() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = project(dir.path(), "a");
        assert_eq!(session.active_figure, 0);
        assert!(std::ptr::eq(
            session.figure(),
            &session.project().figures[0]
        ));
        assert_eq!(session.figure().slug, "a");

        // The Figure is the one the index names; the tab is named after the Project.
        session
            .history
            .edit(|p| {
                p.figures.push(Figure::new("other"));
                Ok::<_, digiplot_core::ProjectError>(())
            })
            .unwrap();
        session.active_figure = 1;
        assert_eq!(session.figure().slug, "other");
        assert_eq!(session.project().name, "a");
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
        let figure = session
            .file
            .new_figure_from_file(session.history.project(), &image)
            .unwrap();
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
        let mut figure = session
            .file
            .new_figure_from_file(session.history.project(), &other)
            .unwrap();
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
        let figure = s
            .file
            .new_figure_from_file(s.history.project(), &third)
            .unwrap();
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
}
