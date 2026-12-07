// Release builds are GUI programs without a console window; debug builds keep it for panics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! digiplot: the standalone figure digitiser, a Slint UI over `digiplot-core`.
//!
//! The UI keeps only view state (mode, [`View`], the drag in progress); every Project change
//! goes through core's [`History`], and a Project is saved back into its own folder.
//!
//! `digiplot [<name>.digiplot]` opens the given Project folder at start.

mod view;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use digiplot_core::{CropRegion, History, Project, ProjectError};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use slint::{CloseRequestResponse, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use view::{Rect, View, wheel_factor};

slint::include_modules!();

/// Mouse buttons as the canvas reports them.
const BUTTON_LEFT: i32 = 0;

/// An open Project: its folder, its History, the state last saved, and the view of its image.
struct Session {
    folder: PathBuf,
    history: History,
    saved: Project,
    view: View,
    /// Re-fit whenever the canvas is resized, until the user zooms or pans. The canvas goes
    /// through transient sizes while the window opens, so one fit at load time is not enough.
    auto_fit: bool,
}

impl Session {
    fn project(&self) -> &Project {
        self.history.project()
    }

    fn is_dirty(&self) -> bool {
        self.history.project() != &self.saved
    }
}

/// The pointer drag in progress on the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// Moving the image; `last` is the previous pointer position (screen).
    Pan {
        button: i32,
        last: (f64, f64),
    },
    /// Dragging a Crop region from `start` to `current`, in image pixels so a wheel zoom during
    /// the drag keeps both corners on the image.
    Crop {
        start: (f64, f64),
        current: (f64, f64),
    },
}

struct App {
    session: Option<Session>,
    mode: Mode,
    drag: Drag,
    /// Image pixel under the pointer, if it is over the shown region.
    cursor: Option<(f64, f64)>,
    status: String,
    status_error: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            session: None,
            mode: Mode::Navigate,
            drag: Drag::None,
            cursor: None,
            status: String::new(),
            status_error: false,
        }
    }
}

impl App {
    fn info(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_error = false;
    }

    fn error(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_error = true;
    }

    /// Show the Crop region (or the whole image) and fit it. Crop mode shows the whole image,
    /// with the current Crop region outlined, so a new one can be dragged anywhere.
    fn frame(&mut self, ui: &AppWindow) {
        let mode = self.mode;
        if let Some(s) = &mut self.session {
            let crop = match mode {
                Mode::Crop => None,
                _ => s.project().crop.map(Rect::from),
            };
            s.view.set_crop(crop);
            fit(ui, s);
        }
    }

    fn set_mode(&mut self, ui: &AppWindow, mode: Mode) {
        if self.session.is_none() || mode == self.mode {
            return;
        }
        self.mode = mode;
        self.drag = Drag::None;
        self.frame(ui);
        match mode {
            Mode::Crop => {
                self.info("Crop mode: drag a rectangle over the region to keep. Esc leaves.")
            }
            _ => self.info("Navigate mode."),
        }
    }

    /// Apply a Project edit through the History; a refusal from core goes to the status line.
    fn edit(&mut self, f: impl FnOnce(&mut Project) -> Result<(), ProjectError>) -> bool {
        let Some(s) = &mut self.session else {
            return false;
        };
        match s.history.edit(f) {
            Ok(()) => true,
            Err(e) => {
                self.error(format!("Refused: {e}"));
                false
            }
        }
    }

    fn drag_start(&mut self, pan: bool, button: i32, at: (f64, f64)) {
        if self.session.is_none() || self.drag != Drag::None {
            return;
        }
        self.drag = if pan || self.mode == Mode::Navigate {
            Drag::Pan { button, last: at }
        } else if let (Mode::Crop, BUTTON_LEFT, Some(s)) = (self.mode, button, &self.session) {
            let start = s.view.screen_to_image(at.0, at.1);
            Drag::Crop {
                start,
                current: start,
            }
        } else {
            Drag::None
        };
    }

    fn pointer_moved(&mut self, at: (f64, f64)) {
        let Some(s) = &mut self.session else {
            return;
        };
        match &mut self.drag {
            Drag::Pan { last, .. } => {
                s.view.pan(at.0 - last.0, at.1 - last.1);
                s.auto_fit = false;
                *last = at;
            }
            Drag::Crop { current, .. } => *current = s.view.screen_to_image(at.0, at.1),
            Drag::None => {}
        }
        self.cursor = s
            .view
            .shows(at.0, at.1)
            .then(|| s.view.screen_to_image(at.0, at.1));
    }

    fn drag_end(&mut self, ui: &AppWindow, button: i32, at: (f64, f64)) {
        match self.drag {
            Drag::Pan { button: b, .. } if b == button => self.drag = Drag::None,
            Drag::Crop { start, .. } if button == BUTTON_LEFT => {
                self.drag = Drag::None;
                self.finish_crop(ui, start, at);
            }
            _ => {}
        }
    }

    /// `start` in image pixels, `end` on the screen.
    fn finish_crop(&mut self, ui: &AppWindow, start: (f64, f64), end: (f64, f64)) {
        let Some(s) = &self.session else {
            return;
        };
        let start = s.view.image_to_screen(start.0, start.1);
        let Some(r) = s.view.drag_rect(start, end) else {
            self.error("Crop region too small: drag a larger rectangle over the image.");
            return;
        };
        let crop = match CropRegion::new(r.x, r.y, r.width, r.height) {
            Ok(c) => c,
            Err(e) => {
                self.error(format!("Refused: {e}"));
                return;
            }
        };
        if self.edit(|p| p.set_crop(Some(crop))) {
            self.mode = Mode::Navigate;
            self.frame(ui);
            self.info(format!("Crop region set: {}.", crop_text(Some(crop))));
        }
    }

    fn clear_crop(&mut self, ui: &AppWindow) {
        let has_crop = self
            .session
            .as_ref()
            .is_some_and(|s| s.project().crop.is_some());
        if has_crop && self.edit(|p| p.set_crop(None)) {
            self.frame(ui);
            self.info("Crop region cleared.");
        }
    }

    fn save(&mut self) {
        let Some(s) = &mut self.session else {
            return;
        };
        let folder = s.folder.display().to_string();
        match s.project().save(&s.folder) {
            Ok(()) => {
                s.saved = s.project().clone();
                self.info(format!("Saved {folder}."));
            }
            Err(e) => self.error(format!("Could not save {folder}: {e}")),
        }
    }
}

/// Fit the view to the canvas, and keep it fitted on resize until the user zooms or pans.
fn fit(ui: &AppWindow, s: &mut Session) {
    s.view.set_viewport(
        f64::from(ui.get_canvas_width()),
        f64::from(ui.get_canvas_height()),
    );
    s.view.fit();
    s.auto_fit = true;
}

fn crop_text(crop: Option<CropRegion>) -> String {
    match crop {
        Some(c) => format!(
            "x {:.0}, y {:.0}, {:.0} × {:.0} px",
            c.x, c.y, c.width, c.height
        ),
        None => "none".into(),
    }
}

fn image_rect(r: Rect) -> ImageRect {
    ImageRect {
        x: r.x as f32,
        y: r.y as f32,
        width: r.width as f32,
        height: r.height as f32,
    }
}

/// Copy the App's state into the window (everything but the image itself).
fn push(ui: &AppWindow, app: &App) {
    ui.set_status(app.status.as_str().into());
    ui.set_status_error(app.status_error);
    ui.set_mode(app.mode);
    ui.set_panning(matches!(app.drag, Drag::Pan { .. }));
    ui.set_cursor_info(match app.cursor {
        Some((x, y)) => format!("x {x:.1}, y {y:.1} px").into(),
        None => "".into(),
    });

    let Some(s) = &app.session else {
        ui.set_window_title("digiplot".into());
        ui.set_has_project(false);
        ui.set_has_crop(false);
        ui.set_show_crop(false);
        ui.set_rubber_visible(false);
        return;
    };
    let p = s.project();
    let dirty = if s.is_dirty() { "*" } else { "" };
    ui.set_window_title(format!("{}{dirty} - digiplot", p.name).into());
    ui.set_has_project(true);
    ui.set_project_name(p.name.as_str().into());
    ui.set_project_folder(s.folder.display().to_string().into());
    ui.set_image_info(format!("{} × {} px", p.image_width, p.image_height).into());
    ui.set_crop_info(crop_text(p.crop).into());
    ui.set_has_crop(p.crop.is_some());

    let v = &s.view;
    let image = v.image();
    ui.set_image_width(image.width as f32);
    ui.set_image_height(image.height as f32);
    ui.set_zoom(v.zoom() as f32);
    ui.set_offset_x(v.offset().0 as f32);
    ui.set_offset_y(v.offset().1 as f32);
    ui.set_region(image_rect(v.region()));
    ui.set_show_crop(app.mode == Mode::Crop && p.crop.is_some());
    if let Some(c) = p.crop {
        ui.set_crop(image_rect(Rect::from(c)));
    }
    let rubber = match app.drag {
        Drag::Crop { start, current } => v.drag_area(
            v.image_to_screen(start.0, start.1),
            v.image_to_screen(current.0, current.1),
        ),
        _ => None,
    };
    ui.set_rubber_visible(rubber.is_some());
    if let Some(r) = rubber {
        ui.set_rubber(image_rect(r));
    }
}

/// Shared handle for the callbacks: the window and the App state.
#[derive(Clone)]
struct Ctx {
    ui: slint::Weak<AppWindow>,
    app: Rc<RefCell<App>>,
}

impl Ctx {
    /// Run `f` on the window and the App, then refresh the window. Never call a (modal) dialog
    /// inside `f`: the App stays borrowed until it returns.
    fn update(&self, f: impl FnOnce(&AppWindow, &mut App)) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let mut app = self.app.borrow_mut();
        f(&ui, &mut app);
        push(&ui, &app);
    }

    /// Ask before dropping unsaved changes; true if there are none or the user agrees.
    fn confirm_discard(&self) -> bool {
        let name = {
            let app = self.app.borrow();
            match &app.session {
                Some(s) if s.is_dirty() => s.project().name.clone(),
                _ => return true,
            }
        };
        let mut dialog = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Unsaved changes")
            .set_description(format!("{name} has unsaved changes. Discard them?"))
            .set_buttons(MessageButtons::YesNo);
        if let Some(ui) = self.ui.upgrade() {
            dialog = dialog.set_parent(&ui.window().window_handle());
        }
        dialog.show() == MessageDialogResult::Yes
    }

    fn file_dialog(&self, title: &str) -> FileDialog {
        let dialog = FileDialog::new().set_title(title);
        match self.ui.upgrade() {
            Some(ui) => dialog.set_parent(&ui.window().window_handle()),
            None => dialog,
        }
    }

    /// Open image…: pick a PNG/JPEG, then the folder to create `<stem>.digiplot/` in.
    fn open_image(&self) {
        if !self.confirm_discard() {
            return;
        }
        let Some(image) = self
            .file_dialog("Open a figure image")
            .add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let mut folder_dialog = self.file_dialog("Choose where to create the Project folder");
        if let Some(dir) = image.parent() {
            folder_dialog = folder_dialog.set_directory(dir);
        }
        let Some(parent) = folder_dialog.pick_folder() else {
            return;
        };
        match Project::create(&image, &parent) {
            Ok((project, folder)) => self.load(project, folder, "Created"),
            Err(e) => self.update(|_, app| {
                app.error(format!(
                    "Could not create a Project from {} in {}: {e}",
                    image.display(),
                    parent.display()
                ))
            }),
        }
    }

    /// Open Project…: pick a `<name>.digiplot` folder.
    fn open_project(&self) {
        if !self.confirm_discard() {
            return;
        }
        if let Some(folder) = self
            .file_dialog("Open a Project folder (<name>.digiplot)")
            .pick_folder()
        {
            self.open_folder(folder);
        }
    }

    fn open_folder(&self, folder: PathBuf) {
        match Project::open(&folder) {
            Ok(project) => self.load(project, folder, "Opened"),
            Err(e) => {
                self.update(|_, app| app.error(format!("Could not open {}: {e}", folder.display())))
            }
        }
    }

    /// Show a Project: decode its image, reset the History and the view.
    fn load(&self, project: Project, folder: PathBuf, verb: &str) {
        let decoded = match project.load_image(&folder) {
            Ok(image) => image.to_rgba8(),
            Err(e) => {
                self.update(|_, app| {
                    app.error(format!(
                        "Could not read the image of {}: {e}",
                        folder.display()
                    ))
                });
                return;
            }
        };
        let (w, h) = decoded.dimensions();
        let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(decoded.as_raw(), w, h);
        drop(decoded);
        self.update(|ui, app| {
            ui.set_source(Image::from_rgba8(pixels));
            let message = format!("{verb} {}.", folder.display());
            app.session = Some(Session {
                folder,
                history: History::new(project.clone()),
                saved: project,
                view: View::new(f64::from(w), f64::from(h)),
                auto_fit: true,
            });
            app.mode = Mode::Navigate;
            app.drag = Drag::None;
            app.cursor = None;
            app.frame(ui);
            app.info(message);
        });
    }
}

fn connect(ui: &AppWindow, ctx: &Ctx) {
    let c = ctx.clone();
    ui.on_open_image(move || c.open_image());
    let c = ctx.clone();
    ui.on_open_project(move || c.open_project());
    let c = ctx.clone();
    ui.on_save_project(move || c.update(|_, app| app.save()));
    let c = ctx.clone();
    ui.on_set_mode(move |mode| c.update(|ui, app| app.set_mode(ui, mode)));
    let c = ctx.clone();
    ui.on_clear_crop(move || c.update(|ui, app| app.clear_crop(ui)));
    let c = ctx.clone();
    ui.on_fit_view(move || {
        c.update(|ui, app| {
            if let Some(s) = &mut app.session {
                fit(ui, s);
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_resized(move || {
        c.update(|ui, app| {
            if let Some(s) = &mut app.session {
                s.view.set_viewport(
                    f64::from(ui.get_canvas_width()),
                    f64::from(ui.get_canvas_height()),
                );
                if s.auto_fit {
                    s.view.fit();
                }
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_drag_start(move |pan, button, x, y| {
        c.update(|_, app| app.drag_start(pan, button, (f64::from(x), f64::from(y))))
    });
    let c = ctx.clone();
    ui.on_canvas_moved(move |x, y| {
        c.update(|_, app| app.pointer_moved((f64::from(x), f64::from(y))))
    });
    let c = ctx.clone();
    ui.on_canvas_drag_end(move |button, x, y| {
        c.update(|ui, app| app.drag_end(ui, button, (f64::from(x), f64::from(y))))
    });
    let c = ctx.clone();
    ui.on_canvas_drag_cancel(move || c.update(|_, app| app.drag = Drag::None));
    let c = ctx.clone();
    ui.on_canvas_left(move || c.update(|_, app| app.cursor = None));
    let c = ctx.clone();
    ui.on_canvas_wheel(move |x, y, delta| {
        c.update(|_, app| {
            if let Some(s) = &mut app.session {
                s.view
                    .zoom_at(f64::from(x), f64::from(y), wheel_factor(f64::from(delta)));
                s.auto_fit = false;
            }
        })
    });
    let c = ctx.clone();
    ui.on_canvas_escape(move || {
        c.update(|ui, app| {
            if matches!(app.drag, Drag::Crop { .. }) {
                app.drag = Drag::None;
            } else if app.mode == Mode::Crop {
                app.set_mode(ui, Mode::Navigate);
            }
        })
    });
    let c = ctx.clone();
    ui.window().on_close_requested(move || {
        if c.confirm_discard() {
            CloseRequestResponse::HideWindow
        } else {
            CloseRequestResponse::KeepWindowShown
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    let ctx = Ctx {
        ui: ui.as_weak(),
        app: Rc::new(RefCell::new(App::default())),
    };
    connect(&ui, &ctx);
    ctx.update(|_, app| app.info("Open an image (PNG or JPEG) or a Project to start."));

    if let Some(arg) = std::env::args_os().nth(1) {
        let c = ctx.clone();
        // After the event loop starts, so the canvas has its size for the first fit.
        slint::Timer::single_shot(Duration::ZERO, move || c.open_folder(PathBuf::from(arg)));
    }
    ui.run()
}
