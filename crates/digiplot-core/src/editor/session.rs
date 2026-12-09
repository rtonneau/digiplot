//! What an open Project keeps besides where it lives: its [`History`], the Project as last saved
//! (what the dirty mark compares with), the Figure shown and its view and image, the Image
//! colours, and what is kept for the Figures that are not shown. It has no file system and no
//! UI, so the desktop window and a web page share it and it is unit-tested.
//!
//! The Session never reads or writes the Project's files. The image of a Figure it has not shown
//! comes from the host's [`Storage`]: every call that may need one takes it. A Save is
//! [`Session::save`] (or the host's own, then [`Session::saved_as`]). The desktop's storage is the
//! Project folder, which keeps its own concerns (Drafts, autosave, the two-writer guard) in
//! `tabs.rs`; the web build's is [`MemoryStorage`](super::storage::MemoryStorage).

use std::time::SystemTime;

use super::storage::Storage;
use super::view::View;
use crate::{CropRegion, Figure, History, IoError, Project, RgbaImage, StepReport};

/// What tells the image copy a Figure was read from apart from another with the same file name
/// and pixel size: the length and the modification time of the copy, as the host knows them
/// (`None` if it cannot say). Only compared for equality, within one process.
pub type ImageStamp = Option<(u64, Option<SystemTime>)>;

/// What [`Session::resync`] did.
#[derive(Debug)]
pub struct Resynced {
    /// Another Figure is shown than before: its image is in the Session, and what belongs to the
    /// Figure shown (selection, Calibration run) starts afresh (see `Tab::figure_switched`).
    pub changed: bool,
    /// Why the Figure asked for could not be shown (its image cannot be read), if it could not.
    pub error: Option<IoError>,
}

/// What [`Session::step`] did.
#[derive(Debug)]
pub struct StepOutcome {
    /// The Session followed the step to the Figure it should show (see [`Session::follow_step`]).
    pub resynced: Resynced,
    /// The Crop region of the Figure shown after the step is not the one of the Figure shown
    /// before it (meaningful when the Figure is the same one: see [`Resynced::changed`]).
    pub crop_changed: bool,
}

/// An open Project: its History, the state last saved, the Figure shown (its image, view and
/// edits) and the view of that image.
pub struct Session {
    pub history: History,
    pub saved: Project,
    /// Index of the Figure the Session shows and edits (see [`Session::set_active_figure`]). The
    /// fields below, from `view` to `colours_for`, belong to that Figure.
    pub active_figure: usize,
    pub view: View,
    /// Re-fit whenever the canvas is resized, until the user zooms or pans. The canvas goes
    /// through transient sizes while the window opens, so one fit at load time is not enough.
    pub auto_fit: bool,
    /// The full source image, kept to compute the Image colours.
    pub image: RgbaImage,
    /// Image colours of the Crop region in `colours_for` (see `App::refresh_colours`).
    pub image_colours: Vec<[u8; 3]>,
    /// The Crop region `image_colours` was computed for; `None` until first computed.
    pub colours_for: Option<Option<CropRegion>>,
    /// What identifies the Figure whose state the fields above hold (see [`FigureKey`]).
    shown: FigureKey,
    /// What the Figures that are not the shown one keep of the fields above (their view, so its
    /// zoom and pan come back, and the image read for them). A Figure never shown has no entry.
    /// An entry is reused only for a Figure with the same [`FigureKey`], and dropped by
    /// [`Session::forget_figure`].
    parked: Vec<(FigureKey, FigureState)>,
}

/// What a parked [`FigureState`] was read for: the Figure's slug and image (its file name and
/// pixel size, and the [`ImageStamp`] of the image copy). A Figure that takes the slug of one
/// removed has another key unless its image is the same file, so it never inherits that Figure's
/// view and image.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FigureKey {
    slug: String,
    image_file: String,
    width: u32,
    height: u32,
    stamp: ImageStamp,
}

impl FigureKey {
    /// True if `figure` is the Figure this key was read for, by slug, image file and pixel size
    /// (not the stamp of the copy, which a Save may change under a Figure that is shown).
    fn is_figure_of(&self, figure: &Figure) -> bool {
        self.slug == figure.slug
            && self.image_file == figure.image_file
            && self.width == figure.image_width
            && self.height == figure.image_height
    }

    fn of(figure: &Figure, stamp: ImageStamp) -> Self {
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
    image: RgbaImage,
    image_colours: Vec<[u8; 3]>,
    colours_for: Option<Option<CropRegion>>,
}

impl Session {
    /// A Project as opened or created, showing its first Figure: `image` is that Figure's decoded
    /// image and `stamp` the [`ImageStamp`] of its copy.
    pub fn new(project: Project, image: RgbaImage, stamp: ImageStamp) -> Self {
        let active_figure = 0;
        let shown = FigureKey::of(&project.figures[active_figure], stamp);
        let (w, h) = image.dimensions();
        Self {
            history: History::new(project.clone()),
            saved: project,
            active_figure,
            view: View::new(f64::from(w), f64::from(h)),
            auto_fit: true,
            image,
            image_colours: Vec::new(),
            colours_for: None,
            shown,
            parked: Vec::new(),
        }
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

    /// The decoded image of the Figure at `index`, for a request (an agent's) that names a Figure
    /// without showing it: the shown image, a parked one, else read through `storage`. The
    /// Session is not changed: the Figure shown stays shown and nothing is parked.
    pub fn image_of(&self, index: usize, storage: &dyn Storage) -> Result<RgbaImage, String> {
        let target = self
            .history
            .project()
            .figure(index)
            .map_err(|e| e.to_string())?;
        if self.shows_figure(index) {
            return Ok(self.image.clone());
        }
        let key = FigureKey::of(target, storage.image_stamp(target));
        if let Some((_, parked)) = self.parked.iter().find(|(k, _)| *k == key) {
            return Ok(parked.image.clone());
        }
        storage
            .load_image(target)
            .map_err(|e| format!("cannot read the image of Figure `{}`: {e}", target.slug))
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
    /// shown before is read through `storage` and framed). True if the Figure changed; false for
    /// the Figure already shown (the index it has now becomes the active one, as after a Figure
    /// before it was removed) and for an index that names none. On an error (its image cannot
    /// be read) nothing changes.
    pub fn set_active_figure(
        &mut self,
        index: usize,
        storage: &dyn Storage,
    ) -> Result<bool, IoError> {
        let project = self.history.project();
        let Some(target) = project.figures.get(index) else {
            return Ok(false);
        };
        if self.shown.is_figure_of(target) {
            self.active_figure = index;
            return Ok(false);
        }
        let target_key = FigureKey::of(target, storage.image_stamp(target));
        let incoming = match self.parked.iter().position(|(key, _)| *key == target_key) {
            Some(i) => self.parked.remove(i).1,
            None => {
                let image = storage.load_image(target)?;
                let (w, h) = image.dimensions();
                FigureState {
                    view: View::new(f64::from(w), f64::from(h)),
                    auto_fit: true,
                    image,
                    image_colours: Vec::new(),
                    colours_for: None,
                }
            }
        };
        let outgoing = FigureState {
            view: std::mem::replace(&mut self.view, incoming.view),
            auto_fit: std::mem::replace(&mut self.auto_fit, incoming.auto_fit),
            image: std::mem::replace(&mut self.image, incoming.image),
            image_colours: std::mem::replace(&mut self.image_colours, incoming.image_colours),
            colours_for: std::mem::replace(&mut self.colours_for, incoming.colours_for),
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
    pub fn resync(&mut self, prefer: Option<usize>, storage: &dyn Storage) -> Resynced {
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
            match self.set_active_figure(index, storage) {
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
    pub fn follow_step(
        &mut self,
        report: StepReport,
        figures_before: usize,
        storage: &dyn Storage,
    ) -> Resynced {
        let gone = self.history.project().figures.len() < figures_before;
        self.resync(report.figure.filter(|_| !gone), storage)
    }

    /// Undo (`back`) or redo one step of the History, and follow it to the Figure it changed
    /// (see [`Session::follow_step`]). `None` if there is no step to take.
    pub fn step(&mut self, back: bool, storage: &dyn Storage) -> Option<StepOutcome> {
        let crop = self.figure().crop;
        let figures_before = self.project().figures.len();
        let report = if back {
            self.history.undo_step()
        } else {
            self.history.redo_step()
        }?;
        let resynced = self.follow_step(report, figures_before, storage);
        Some(StepOutcome {
            crop_changed: self.figure().crop != crop,
            resynced,
        })
    }

    /// The Project was saved as `project`: it is the state last saved. The Save deleted the
    /// folders of the Figures it no longer lists, so the History forgets the steps that would
    /// bring one back (see [`History::prune`]): `storage` tells whether every Figure of a
    /// Project still has its image.
    pub fn saved_as(&mut self, project: Project, storage: &dyn Storage) {
        self.history.prune(|p| storage.has_images(p));
        self.saved = project;
    }

    /// Save the Project through `storage`, and make it the state last saved (see
    /// [`Session::saved_as`]). On an error nothing changes here.
    pub fn save(&mut self, storage: &mut dyn Storage) -> Result<(), IoError> {
        let project = self.project().clone();
        storage.write_project(&project)?;
        self.saved_as(project, storage);
        Ok(())
    }

    /// Call the Project `name`: an undo step like any rename.
    pub fn name_project(&mut self, name: &str) {
        let _ = self.history.edit(|p| {
            p.name = name.to_string();
            Ok::<(), std::convert::Infallible>(())
        });
    }

    pub fn project(&self) -> &Project {
        self.history.project()
    }

    /// The Figure the Session shows and edits (see [`Session::active_figure`]).
    pub fn figure(&self) -> &Figure {
        &self.history.project().figures[self.active_figure]
    }

    /// The Project has changes since it was last saved.
    pub fn is_dirty(&self) -> bool {
        self.history.project() != &self.saved
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Cursor;

    use super::*;
    use crate::editor::storage::MemoryStorage;
    use crate::{CropRegion, ProjectError, add_figure, remove_figure};

    /// A PNG of `width` x `height` pixels, all `value`.
    fn png(width: u32, height: u32, value: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        RgbaImage::from_raw(width, height, vec![value; (width * height * 4) as usize])
            .unwrap()
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    /// The host of a test Session: a [`MemoryStorage`] that counts the images it was asked to
    /// read (no file system).
    struct Host {
        storage: MemoryStorage,
        reads: Cell<usize>,
    }

    impl Storage for Host {
        fn image_stamp(&self, figure: &Figure) -> ImageStamp {
            self.storage.image_stamp(figure)
        }

        fn read_image(&self, figure: &Figure) -> Result<Vec<u8>, IoError> {
            self.reads.set(self.reads.get() + 1);
            self.storage.read_image(figure)
        }

        fn write_project(&mut self, project: &Project) -> Result<(), IoError> {
            self.storage.write_project(project)
        }

        fn can_save_in_place(&self) -> bool {
            self.storage.can_save_in_place()
        }

        fn has_images(&self, project: &Project) -> bool {
            self.storage.has_images(project)
        }
    }

    impl Host {
        /// A Project "a" of one Figure with an 8 x 6 image, and the Session that shows it.
        fn open() -> (Self, Session) {
            let (project, bytes) = Project::from_image_bytes("a", &png(8, 6, 255)).unwrap();
            let host = Self {
                storage: MemoryStorage::new(bytes),
                reads: Cell::new(0),
            };
            let figure = &project.figures[0];
            let image = host.storage.load_image(figure).unwrap();
            let stamp = host.storage.image_stamp(figure);
            (host, Session::new(project, image, stamp))
        }

        /// [`Host::open`] with a second Figure, "second", of 20 x 10 pixels.
        fn two_figures() -> (Self, Session) {
            let (mut host, mut session) = Self::open();
            host.add_figure(&mut session, "second", 20, 10, 200);
            (host, session)
        }

        /// Add a Figure named `name` with an image of `width` x `height` pixels to the Project.
        fn add_figure(
            &mut self,
            session: &mut Session,
            name: &str,
            width: u32,
            height: u32,
            value: u8,
        ) -> usize {
            let bytes = png(width, height, value);
            let figure = Figure::from_image_bytes(session.project(), name, &bytes).unwrap();
            self.storage.add_image(&figure, bytes);
            add_figure(&mut session.history, figure).unwrap()
        }

        fn show(&self, session: &mut Session, index: usize) -> Result<bool, IoError> {
            session.set_active_figure(index, self)
        }

        fn resync(&self, session: &mut Session, prefer: Option<usize>) -> Resynced {
            session.resync(prefer, self)
        }

        fn step(&self, session: &mut Session, back: bool) -> Option<StepOutcome> {
            session.step(back, self)
        }

        fn image_of(&self, session: &Session, index: usize) -> Result<RgbaImage, String> {
            session.image_of(index, self)
        }

        /// Lose the image copy of `figure`, as a Save that deleted its folder does.
        fn lose(&mut self, figure: &Figure) {
            self.storage.remove_image(figure);
        }
    }

    fn add_dataset(session: &mut Session, figure: usize, name: &str) {
        session
            .history
            .edit_figure(figure, |f| f.add_dataset(name).map(|_| ()))
            .unwrap();
    }

    #[test]
    fn a_session_shows_its_active_figure_which_is_the_first_one_for_now() {
        let (_, mut session) = Host::open();
        assert_eq!(session.active_figure, 0);
        assert!(std::ptr::eq(
            session.figure(),
            &session.project().figures[0]
        ));
        assert_eq!(session.figure().slug, "a");

        // The Figure is the one the index names; the Session is named after the Project.
        session
            .history
            .edit(|p| {
                p.figures.push(Figure::new("other"));
                Ok::<_, ProjectError>(())
            })
            .unwrap();
        session.active_figure = 1;
        assert_eq!(session.figure().slug, "other");
        assert_eq!(session.project().name, "a");
    }

    #[test]
    fn a_new_session_is_clean_and_framed_and_an_edit_makes_it_dirty_until_undone_or_saved() {
        let (host, mut session) = Host::open();
        assert!(!session.is_dirty());
        assert!(session.auto_fit && session.image_colours.is_empty());
        assert_eq!(session.colours_for, None);
        assert_eq!(session.image.dimensions(), (8, 6));
        assert_eq!(session.view.image().width, 8.0);

        add_dataset(&mut session, 0, "OH");
        assert!(session.is_dirty());
        assert!(session.history.undo());
        assert!(!session.is_dirty(), "back to what was saved");
        assert!(session.history.redo());
        assert!(session.is_dirty());

        // A Save makes the Project as it is the state last saved; an undo past it is a change.
        let project = session.project().clone();
        session.saved_as(project, &host);
        assert!(!session.is_dirty());
        assert!(session.history.undo());
        assert!(session.is_dirty());
    }

    #[test]
    fn switching_figure_keeps_each_figures_view() {
        let (host, mut session) = Host::two_figures();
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
        assert!(host.show(&mut session, 1).unwrap());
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
        assert!(host.show(&mut session, 0).unwrap());
        assert_eq!(session.image.dimensions(), (8, 6));
        assert_eq!((session.view.zoom(), session.view.offset()), first);
        assert!(!session.auto_fit);
        // And the second is as it was left too.
        assert!(host.show(&mut session, 1).unwrap());
        assert_eq!((session.view.zoom(), session.view.offset()), second);
        assert_eq!(session.image.dimensions(), (20, 10));
        // The Project is the same one throughout; showing a Figure is not a change to save.
        assert_eq!(session.project().name, "a");
        let project = session.project().clone();
        session.saved_as(project, &host);
        host.show(&mut session, 0).unwrap();
        assert!(!session.is_dirty());
    }

    #[test]
    fn a_figure_shown_before_comes_back_without_its_image_being_read_again() {
        let (host, mut session) = Host::two_figures();
        assert_eq!(host.reads.get(), 0, "the first image came with the Session");
        host.show(&mut session, 1).unwrap();
        assert_eq!(host.reads.get(), 1);
        host.show(&mut session, 0).unwrap();
        host.show(&mut session, 1).unwrap();
        assert_eq!(
            host.reads.get(),
            1,
            "both are parked or shown: nothing read"
        );
    }

    #[test]
    fn switching_to_the_shown_figure_or_to_none_changes_nothing() {
        let (host, mut session) = Host::two_figures();
        assert!(!host.show(&mut session, 0).unwrap());
        assert!(!host.show(&mut session, 2).unwrap());
        assert_eq!(session.active_figure, 0);
        assert_eq!(session.image.dimensions(), (8, 6));
        assert_eq!(host.reads.get(), 0);
    }

    #[test]
    fn a_figure_whose_image_is_gone_is_not_shown_and_nothing_changes() {
        let (mut host, mut session) = Host::two_figures();
        let second = session.project().figures[1].clone();
        host.lose(&second);
        assert!(host.show(&mut session, 1).is_err());
        // The Figure asked for is not shown: a caller that goes on to select a Dataset of it
        // (the tree) checks this, and must not select one of the Figure still shown.
        assert!(!session.shows_figure(1));
        assert!(session.shows_figure(0));
        assert_eq!(session.active_figure, 0);
        assert_eq!(session.image.dimensions(), (8, 6));
    }

    #[test]
    fn a_figure_that_takes_the_slug_of_a_removed_one_does_not_inherit_its_view() {
        let (mut host, mut session) = Host::two_figures();
        // Show the second Figure (8 x 6 -> 20 x 10), zoom it, and go back: it is parked.
        host.show(&mut session, 1).unwrap();
        session.view.set_viewport(400.0, 300.0);
        session.view.zoom_at(50.0, 50.0, 3.0);
        session.auto_fit = false;
        let stale_zoom = session.view.zoom();
        host.show(&mut session, 0).unwrap();

        // Remove it and add another Figure that takes its slug, with an image of another size.
        let removed = remove_figure(&mut session.history, 1).unwrap();
        assert_eq!(removed.slug, "second");
        host.add_figure(&mut session, "second", 30, 12, 10);
        assert_eq!(session.project().figures[1].slug, "second");

        // Its own image and a fresh frame, not the removed Figure's.
        assert!(host.show(&mut session, 1).unwrap());
        assert_eq!(session.image.dimensions(), (30, 12));
        assert!(session.auto_fit);
        assert_ne!(session.view.zoom(), stale_zoom);
    }

    #[test]
    fn forgetting_a_figure_drops_what_is_kept_for_it() {
        let (host, mut session) = Host::two_figures();
        host.show(&mut session, 1).unwrap();
        session.auto_fit = false;
        host.show(&mut session, 0).unwrap();
        session.forget_figure("second");
        // Shown again, it is read afresh: framed, not as it was left.
        host.show(&mut session, 1).unwrap();
        assert!(session.auto_fit);
        assert_eq!(host.reads.get(), 2);
        // The Figure shown is not forgotten by this: it stays where it is.
        session.forget_figure("second");
        assert_eq!(session.image.dimensions(), (20, 10));
    }

    #[test]
    fn the_image_of_a_figure_is_the_shown_one_a_parked_one_or_one_read_and_nothing_changes() {
        let (mut host, mut session) = Host::two_figures();
        assert_eq!(host.image_of(&session, 0).unwrap().dimensions(), (8, 6));
        assert_eq!(host.reads.get(), 0, "the shown one is not read");

        // A Figure not shown is read for the request, and is still not shown, nor parked.
        assert_eq!(host.image_of(&session, 1).unwrap().dimensions(), (20, 10));
        assert_eq!(host.reads.get(), 1);
        assert_eq!(host.image_of(&session, 1).unwrap().dimensions(), (20, 10));
        assert_eq!(host.reads.get(), 2, "nothing was kept");
        assert!(session.shows_figure(0) && !session.shows_figure(1));

        // A parked one is not read again.
        host.show(&mut session, 1).unwrap();
        host.show(&mut session, 0).unwrap();
        let reads = host.reads.get();
        assert_eq!(host.image_of(&session, 1).unwrap().dimensions(), (20, 10));
        assert_eq!(host.reads.get(), reads);

        // A Figure the Project has not, or one whose image is gone, is an error.
        assert!(host.image_of(&session, 5).is_err());
        session.forget_figure("second");
        let second = session.project().figures[1].clone();
        host.lose(&second);
        let err = host.image_of(&session, 1).unwrap_err();
        assert!(
            err.starts_with("cannot read the image of Figure `second`"),
            "{err}"
        );
    }

    #[test]
    fn edits_go_to_the_active_figure() {
        let (host, mut session) = Host::two_figures();
        host.show(&mut session, 1).unwrap();
        let index = session.active_figure;
        add_dataset(&mut session, index, "OH");
        assert!(session.project().figures[0].datasets.is_empty());
        assert_eq!(session.figure().datasets.len(), 1);
    }

    #[test]
    fn undoing_an_add_keeps_the_figure_shown_when_it_is_still_there() {
        let (mut host, mut session) = Host::two_figures();
        // A third Figure, C, added last; the first one, A, is shown (it never left).
        host.add_figure(&mut session, "third", 12, 12, 7);
        assert_eq!(session.project().figures.len(), 3);
        assert_eq!(session.active_figure, 0);

        // Undoing the add of C leaves A shown, not the clamped B.
        let stepped = host.step(&mut session, true).unwrap();
        assert!(!stepped.resynced.changed && stepped.resynced.error.is_none());
        assert_eq!(session.project().figures.len(), 2);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (0, "a")
        );
        assert_eq!(session.image.dimensions(), (8, 6));

        // Redoing it shows C again (it is the Figure the step changed and it is back).
        let stepped = host.step(&mut session, false).unwrap();
        assert!(stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (2, "third")
        );
        // With B shown, an undo of the add of C leaves B shown too (not the last Figure).
        assert!(host.show(&mut session, 1).unwrap());
        let stepped = host.step(&mut session, true).unwrap();
        assert!(!stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (1, "second")
        );
    }

    #[test]
    fn undo_switches_to_the_figure_the_step_changed() {
        let (host, mut session) = Host::two_figures();
        // The second Figure was edited while the first one is shown (an agent, or an earlier
        // visit): undoing that step shows the second Figure.
        add_dataset(&mut session, 1, "OH");
        add_dataset(&mut session, 0, "H2");
        assert_eq!(session.active_figure, 0);

        // The last step changed Figure 0, which is the one shown: no switch.
        let stepped = host.step(&mut session, true).unwrap();
        assert!(!stepped.resynced.changed && stepped.resynced.error.is_none());
        assert_eq!(session.active_figure, 0);
        assert!(session.figure().datasets.is_empty());

        // The step before changed Figure 1: it is shown first.
        let stepped = host.step(&mut session, true).unwrap();
        assert!(stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (1, "second")
        );
        assert_eq!(session.image.dimensions(), (20, 10));
        assert!(session.figure().datasets.is_empty());

        // Redo goes back to Figure 1's step (already shown), then to Figure 0's, switching back.
        let stepped = host.step(&mut session, false).unwrap();
        assert!(!stepped.resynced.changed);
        assert_eq!(session.figure().datasets.len(), 1);
        let stepped = host.step(&mut session, false).unwrap();
        assert!(stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.image.dimensions()),
            (0, (8, 6))
        );
        assert_eq!(session.figure().datasets.len(), 1);

        // Nothing more to redo: nothing changes.
        assert!(host.step(&mut session, false).is_none());
        assert_eq!(session.active_figure, 0);
    }

    #[test]
    fn a_step_says_whether_the_crop_region_of_the_figure_shown_changed() {
        let (host, mut session) = Host::open();
        let crop = CropRegion::new(1.0, 1.0, 4.0, 3.0).unwrap();
        session
            .history
            .edit_figure(0, |f| f.set_crop(Some(crop)))
            .unwrap();
        add_dataset(&mut session, 0, "OH");
        // Undoing the Dataset leaves the Crop region as it was.
        assert!(!host.step(&mut session, true).unwrap().crop_changed);
        // Undoing the Crop region changes it, and redoing sets it again.
        assert!(host.step(&mut session, true).unwrap().crop_changed);
        assert_eq!(session.figure().crop, None);
        assert!(host.step(&mut session, false).unwrap().crop_changed);
        assert_eq!(session.figure().crop, Some(crop));
        // Two steps back, then nothing more to undo: no step.
        assert!(host.step(&mut session, true).is_some());
        assert!(host.step(&mut session, true).is_none());
    }

    #[test]
    fn an_undone_add_and_a_removed_figure_keep_the_active_figure_in_range() {
        let (host, mut session) = Host::two_figures();
        // The added Figure is shown; undoing its add leaves the first one, not a gone index.
        assert!(host.show(&mut session, 1).unwrap());
        let stepped = host.step(&mut session, true).unwrap();
        assert!(stepped.resynced.changed && stepped.resynced.error.is_none());
        assert_eq!(session.project().figures.len(), 1);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (0, "a")
        );
        assert_eq!(session.image.dimensions(), (8, 6));
        assert!(session.shows_figure(0));

        // Redoing the add shows the Figure again.
        let stepped = host.step(&mut session, false).unwrap();
        assert!(stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.image.dimensions()),
            (1, (20, 10))
        );

        // Removing the Figure shown (what the Remove button does: show another one first) and
        // undoing the removal brings it back, shown.
        assert!(host.show(&mut session, 0).unwrap());
        remove_figure(&mut session.history, 1).unwrap();
        session.forget_figure("second");
        assert!(!host.resync(&mut session, None).changed);
        assert_eq!(session.active_figure, 0);
        let stepped = host.step(&mut session, true).unwrap();
        assert!(stepped.resynced.changed);
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (1, "second")
        );
        assert_eq!(session.image.dimensions(), (20, 10));
    }

    #[test]
    fn removing_a_figure_before_the_shown_one_moves_its_index_not_the_figure() {
        let (host, mut session) = Host::two_figures();
        assert!(host.show(&mut session, 1).unwrap());
        // Zoom the second Figure; removing the first one makes it Figure 0 of the Project.
        session.view.set_viewport(400.0, 300.0);
        session.view.zoom_at(50.0, 50.0, 3.0);
        session.auto_fit = false;
        let zoom = session.view.zoom();
        remove_figure(&mut session.history, 0).unwrap();
        session.forget_figure("a");
        let resynced = host.resync(&mut session, None);
        assert!(!resynced.changed && resynced.error.is_none());
        assert_eq!(
            (session.active_figure, session.figure().slug.as_str()),
            (0, "second")
        );
        assert_eq!(session.view.zoom(), zoom);
        assert!(session.shows_figure(0));
    }

    #[test]
    fn a_figure_that_cannot_be_read_is_skipped_for_the_next_and_the_index_stays_in_range() {
        let (mut host, mut session) = Host::two_figures();
        assert!(host.show(&mut session, 1).unwrap());
        // Undo the add while the second Figure is shown, with the first one's image gone: no
        // Figure can be shown, but the index is inside the Project.
        let first = session.project().figures[0].clone();
        host.lose(&first);
        assert!(session.history.undo());
        let resynced = host.resync(&mut session, Some(0));
        assert!(!resynced.changed && resynced.error.is_some());
        assert_eq!(session.project().figures.len(), 1);
        assert_eq!(session.active_figure, 0);
        let _ = session.figure();
    }

    #[test]
    fn a_save_makes_the_history_forget_the_steps_that_need_a_deleted_figure() {
        let (mut host, mut session) = Host::two_figures();
        let second = session.project().figures[1].clone();
        remove_figure(&mut session.history, 1).unwrap();
        session.forget_figure("second");
        host.resync(&mut session, None);
        // The Save deletes the folder of the removed Figure: its image copy is gone.
        host.lose(&second);
        let project = session.project().clone();
        session.saved_as(project, &host);
        assert!(!session.is_dirty());
        // Nothing can bring it back: neither the removal's undo nor the add's.
        assert!(!session.history.can_undo());
        assert_eq!(session.project().figures.len(), 1);
        assert!(host.storage.has_images(session.project()));
    }

    #[test]
    fn a_save_keeps_the_steps_whose_figures_still_have_their_images() {
        let (host, mut session) = Host::two_figures();
        add_dataset(&mut session, 0, "OH");
        let project = session.project().clone();
        session.saved_as(project, &host);
        assert!(session.history.can_undo());
        assert!(!session.is_dirty());
    }

    #[test]
    fn naming_the_project_is_an_undo_step_like_any_rename() {
        let (_, mut session) = Host::open();
        session.name_project("kept");
        assert_eq!(session.project().name, "kept");
        assert!(session.is_dirty());
        assert!(session.history.undo());
        assert_eq!(session.project().name, "a");
        // The name it already has is no step.
        session.name_project("a");
        assert!(!session.history.can_undo() && !session.is_dirty());
    }

    #[test]
    fn a_project_in_memory_storage_is_opened_switched_edited_undone_and_saved() {
        // The Project opens from its files, as a web page is given it.
        let (project, bytes) = Project::from_image_bytes("a", &png(8, 6, 255)).unwrap();
        let mut host = Host {
            storage: MemoryStorage::new(bytes),
            reads: Cell::new(0),
        };
        assert_eq!(host.storage.open().unwrap(), project);
        let image = host.storage.load_image(&project.figures[0]).unwrap();
        let stamp = host.storage.image_stamp(&project.figures[0]);
        let mut session = Session::new(project, image, stamp);
        assert!(host.storage.can_save_in_place());
        assert!(!session.is_dirty());

        // A second Figure: added (dirty), shown (read once), shown again (not read again).
        host.add_figure(&mut session, "second", 20, 10, 200);
        assert!(session.is_dirty());
        assert!(host.show(&mut session, 1).unwrap());
        assert_eq!(session.image.dimensions(), (20, 10));
        assert_eq!(host.reads.get(), 1);
        assert!(host.show(&mut session, 0).unwrap());
        assert!(host.show(&mut session, 1).unwrap());
        assert_eq!(host.reads.get(), 1);

        // An edit of the Figure shown, then undone: clean again as far as that edit goes.
        let before = session.project().clone();
        add_dataset(&mut session, 1, "OH");
        assert!(session.is_dirty());
        assert_eq!(session.figure().datasets.len(), 1);
        let stepped = host.step(&mut session, true).unwrap();
        assert!(!stepped.resynced.changed);
        assert_eq!(session.project(), &before);
        assert!(session.is_dirty(), "the add of the Figure is not saved yet");

        // Saving writes the Project into the storage and makes it the state last saved.
        session.save(&mut host).unwrap();
        assert!(!session.is_dirty());
        assert_eq!(host.storage.open().unwrap(), *session.project());
        assert!(
            session.history.can_undo(),
            "images are all there: steps kept"
        );

        // An edit after the save is a change; its undo is back to the saved state.
        add_dataset(&mut session, 1, "H2");
        assert!(session.is_dirty());
        assert!(host.step(&mut session, true).is_some());
        assert!(!session.is_dirty());
    }

    #[test]
    fn saving_a_removed_figure_to_memory_storage_drops_its_files_and_the_steps_that_need_them() {
        let (mut host, mut session) = Host::two_figures();
        session.save(&mut host).unwrap();
        let second = session.project().figures[1].clone();
        assert!(host.storage.read_image(&second).is_ok());

        remove_figure(&mut session.history, 1).unwrap();
        session.forget_figure("second");
        host.resync(&mut session, None);
        assert!(session.is_dirty());
        session.save(&mut host).unwrap();

        assert!(!session.is_dirty());
        assert!(host.storage.read_image(&second).is_err());
        assert!(
            !host
                .storage
                .bytes()
                .files
                .keys()
                .any(|k| k.contains("second"))
        );
        assert!(!session.history.can_undo());
        assert_eq!(host.storage.open().unwrap().figures.len(), 1);
    }
}
