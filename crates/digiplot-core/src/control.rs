//! The Control port (ADR 0005): the JSON-line protocol between `digiplot-mcp --connect <port>`
//! (Live mode) and a window started with `digiplot --control <port>`, and both of its ends.
//!
//! Each [`Request`] is one JSON object on one line (UTF-8, ending in `\n`); the window answers each
//! with one [`Reply`] line, in order. A client must open with `{"request": "hello"}`; a first
//! request of another kind, or any line that is not a request, gets an error reply and the
//! connection is closed (so a web page posting to 127.0.0.1 cannot reach it). The listener is on
//! 127.0.0.1 only, with no authentication (like the ArtCraft apps' control ports), and serves one
//! client at a time: a second one gets an error reply and is closed. [`serve`] runs the window's side with any handler (the window hands
//! each request to its UI thread); [`Remote`] is the client, whose methods are what the MCP
//! server's executor needs, with timeouts so a hung window cannot hang the agent.
//!
//! ```json
//! {"request": "hello"}
//! {"hello": {"app": "digiplot", "version": "0.1.0", "protocol": 1}}
//! {"request": "apply", "op": {"op": "add_dataset", "name": "OH", "colour": "#e6194b"}}
//! {"outcome": {"message": "dataset `OH` added at index 0", "changed": true, "dataset": 0}}
//! {"request": "undo"}
//! {"error": "nothing to undo"}
//! ```
//!
//! A request that acts on a Project names it with an optional `project` folder (none: the active
//! tab), and [`Request::ListTabs`] lists what is open ([`TabInfo`]). One that works on a single
//! Figure also takes an optional `figure` (an index or a slug; none: the Figure the window shows),
//! and [`Request::ListFigures`] lists them ([`FigureInfo`]).
//!
//! The results shared by both modes of `digiplot-mcp` ([`ProjectInfo`], [`View`], [`Step`],
//! [`Saved`], [`Exported`], [`ExportedCsv`], [`ExportedAll`], [`FigureAdded`]) are
//! defined here, so the window and the server read the same shapes.

use std::io::{self, BufRead, BufReader, Cursor, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::agent_view::{AgentViewInfo, render_agent_view_with_zones};
use crate::axes::DetectedAxes;
use crate::export::{
    CsvLayout, digitise_command, export_all, export_csv, export_name, save_export,
};
use crate::history::History;
use crate::io::ProjectFile;
use crate::metadata::{MetaField, Metadata, set_field};
use crate::ops::{
    self, DatasetRef, FigureInfo, FigureRef, OpOutcome, Operation, ProjectState, resolve,
};
use crate::overlay::save_overlay;
use crate::project::{CropRegion, Figure, Project, ProjectError};

/// The Control port when `--control` / `--connect` are given without one.
pub const DEFAULT_PORT: u16 = 7994;

/// The version of this protocol; both ends must speak the same.
pub const PROTOCOL: u32 = 1;

/// How long [`Remote`] waits for a reply (and for a write) before giving up.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long [`Remote`] waits for the window to accept a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The `app` a digiplot window says it is in its [`Hello`].
const APP: &str = "digiplot";

const BUSY: &str = "the digiplot window's Control port is busy: another client (a digiplot-mcp) \
     is connected, or a request of a client that gave up waiting is still running in the window. \
     It serves one client at a time: stop the other client, or wait, then call again";

// ---------------------------------------------------------------------------------------------
// Results shared by Headless and Live mode.
// ---------------------------------------------------------------------------------------------

/// A Project with the folder it lives in, as `open_project`, `new_project` and `project_state`
/// return it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectInfo {
    /// The Project folder (`<name>.digiplot`).
    pub folder: PathBuf,
    #[serde(flatten)]
    pub state: ProjectState,
    /// Live mode: the window has changes that are not in the Project files yet (they are written
    /// by the `save` tool or the user's Save). Never set in Headless mode, which saves at once.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unsaved: bool,
    /// What happened on opening (a reload, a switch), if worth saying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl ProjectInfo {
    /// The Figure at index `figure` of the History's current Project, in `folder`, saved
    /// (`unsaved` false), with no note; `Err` if there is no such Figure.
    pub fn new(folder: &Path, history: &History, figure: usize) -> Result<Self, ProjectError> {
        Ok(Self {
            folder: folder.to_path_buf(),
            state: ProjectState::of(history, figure)?,
            unsaved: false,
            note: None,
        })
    }
}

/// What the Agent view should show: `region` in full-image pixels (default: the Crop region,
/// else the whole image), `zoom` in output pixels per image pixel, `max_size` the cap on the
/// output's long side, `zones_of` a Dataset whose Trace zones are tinted on the picture.
///
/// `project` and `figure` are not part of the picture: they name the Project (folder) and the
/// Figure a window should render, as on every request that acts on a Project; none means the
/// active tab and, in it, the Figure the window shows. They are left out of the wire when none, so
/// a window older than the fields still understands the request.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewRequest {
    pub region: Option<CropRegion>,
    pub zoom: Option<f64>,
    pub max_size: Option<u32>,
    #[serde(default)]
    pub zones_of: Option<DatasetRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<FigureRef>,
}

/// A rendered Agent view: PNG bytes (base64 text in JSON) and what they show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    #[serde(with = "base64_bytes")]
    pub png: Vec<u8>,
    pub info: AgentViewInfo,
}

impl View {
    /// Render the Agent view of `figure` over its loaded source `image`, as PNG.
    pub fn render(
        figure: &Figure,
        image: &image::RgbaImage,
        request: ViewRequest,
    ) -> Result<Self, String> {
        let zones_of = request
            .zones_of
            .as_ref()
            .map(|d| resolve(figure, d))
            .transpose()
            .map_err(|e| format!("no view: {e}"))?;
        let (view, info) = render_agent_view_with_zones(
            figure,
            image,
            request.region,
            request.zoom,
            request.max_size,
            zones_of,
        )
        .map_err(|e| format!("no view: {e}"))?;
        let mut png = Vec::new();
        view.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| format!("cannot encode the view as PNG: {e}"))?;
        Ok(Self { png, info })
    }
}

/// The result of an undo or redo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub message: String,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The result of a save.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub message: String,
    pub folder: PathBuf,
}

/// The files an export wrote and the line that imports them into LiterArthur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exported {
    /// The Export (WebPlotDigitizer JSON subset).
    pub export: PathBuf,
    /// The Overlay (verification evidence for a human).
    pub overlay: PathBuf,
    /// `literarthur digitise …`, quoted for a POSIX shell or PowerShell.
    pub digitise_command: String,
}

impl Exported {
    /// Write the Export and the Overlay of `figure` into its `folder` (the Figure's folder, see
    /// [`crate::ProjectFile::figure_folder`]).
    pub fn write(figure: &Figure, folder: &Path) -> Result<Self, String> {
        let export = save_export(figure, folder).map_err(|e| e.to_string())?;
        let overlay =
            save_overlay(figure, folder).map_err(|e| format!("cannot write the Overlay: {e}"))?;
        Ok(Self {
            digitise_command: digitise_command(figure, &export),
            export,
            overlay,
        })
    }
}

/// A Figure added to a Project from an image file (`add_figure`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureAdded {
    pub message: String,
    /// The new Figure: pass its `index` or `slug` as `figure`.
    pub figure: FigureInfo,
    /// Its metadata, which starts as a copy of the Project's Shared metadata (Paper, Source, Record
    /// type, X condition, X unit, Y unit) plus the `name`, if one was given.
    pub metadata: Metadata,
}

/// Add the Figure of the image file `image` to the Project of `history`, as one undo step:
/// `file` copies the image into the Figure's own folder, [`ops::add_figure`] adds the Figure
/// (with a copy of the Shared metadata). `name` is the Figure's name, its metadata `figure`.
/// The Figure folder is made at once and stays on disk until a Save decides (see
/// [`ProjectFile::new_figure_from_file`]). `active` is the Figure a window shows, if any.
pub fn add_figure_from_file(
    file: &mut ProjectFile,
    history: &mut History,
    image: &Path,
    name: Option<&str>,
    active: Option<usize>,
) -> Result<FigureAdded, String> {
    let mut figure = file
        .new_figure_from_file(history.project(), image)
        .map_err(|e| format!("cannot add `{}`: {e}", image.display()))?;
    if let Some(name) = name {
        set_field(&mut figure.metadata, MetaField::Figure, name)
            .map_err(|e| format!("cannot name the Figure `{name}`: {e}"))?;
    }
    let index = ops::add_figure(history, figure).map_err(|e| e.to_string())?;
    let info = FigureInfo::at(history.project(), index, active)
        .ok_or_else(|| "the added Figure is not in the Project".to_string())?;
    Ok(FigureAdded {
        message: format!(
            "Figure {} `{}` added from {}, with the Project's Shared metadata as its own copy",
            info.index,
            info.slug,
            image.display()
        ),
        metadata: history.project().figures[index].metadata.clone(),
        figure: info,
    })
}

/// The CSV of one Figure, written beside its Export (`export_csv`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedCsv {
    /// The file written, `<export name>.csv` in the Figure's folder.
    pub csv: PathBuf,
    pub layout: CsvLayout,
    /// What the file holds.
    pub text: String,
}

impl ExportedCsv {
    /// Write the CSV of `figure` in `layout` into `folder` (the Figure's folder, see
    /// [`crate::ProjectFile::figure_folder`]).
    pub fn write(figure: &Figure, folder: &Path, layout: CsvLayout) -> Result<Self, String> {
        let text = export_csv(figure, layout).map_err(|e| e.to_string())?;
        let csv = folder.join(format!("{}.csv", export_name(figure)));
        std::fs::write(&csv, &text)
            .map_err(|e| format!("cannot write `{}`: {e}", csv.display()))?;
        Ok(Self { csv, layout, text })
    }
}

/// A Figure that `export_all` left out, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFigure {
    pub figure: String,
    pub reason: String,
}

/// What `export_all` wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedAll {
    pub folder: PathBuf,
    pub layout: CsvLayout,
    /// Every file written (the JSON, CSV and Overlay of each Figure), in Figure order.
    pub written: Vec<PathBuf>,
    /// The Figures left out (not calibrated, no points, image missing, or a refused Export).
    pub skipped: Vec<SkippedFigure>,
}

impl ExportedAll {
    /// Export every calibrated Figure with Points of `project` (its files in `project_folder`)
    /// into `out_folder`, see [`export_all`]. An error when nothing could be exported.
    pub fn write(
        project: &Project,
        project_folder: &Path,
        out_folder: &Path,
        layout: CsvLayout,
    ) -> Result<Self, String> {
        let report = export_all(project, project_folder, out_folder, layout)
            .map_err(|e| format!("cannot export all: {e}"))?;
        let skipped: Vec<SkippedFigure> = report
            .skipped
            .iter()
            .map(|(slug, why)| SkippedFigure {
                figure: slug.clone(),
                reason: why.to_string(),
            })
            .collect();
        if report.written.is_empty() {
            let why: Vec<String> = skipped
                .iter()
                .map(|s| format!("{} ({})", s.figure, s.reason))
                .collect();
            return Err(format!(
                "nothing exported to `{}`: no Figure is calibrated with points. Left out: {}",
                out_folder.display(),
                why.join(", ")
            ));
        }
        Ok(Self {
            folder: out_folder.to_path_buf(),
            layout,
            written: report.written,
            skipped,
        })
    }
}

/// What a window says it is, in answer to [`Request::Hello`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// `digiplot`.
    pub app: String,
    /// The window's version.
    pub version: String,
    /// The protocol version it speaks ([`PROTOCOL`]).
    pub protocol: u32,
}

impl Hello {
    /// This build's greeting.
    pub fn this() -> Self {
        Self {
            app: APP.to_string(),
            version: crate::VERSION.to_string(),
            protocol: PROTOCOL,
        }
    }
}

/// One open Project of the window, as [`Request::ListTabs`] lists it. A tab without a Project
/// (the Start page) is not listed: there is nothing in it to act on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabInfo {
    /// The Project folder: what the `project` of a request names.
    pub folder: PathBuf,
    /// The Project's name.
    pub name: String,
    /// The tab the user is on; requests without a `project` act on it.
    pub active: bool,
    /// The Project has changes that are not in the Project files yet.
    pub dirty: bool,
}

/// The error for a request whose `project` is not open: it lists the open tabs.
pub fn unknown_project(folder: &Path, tabs: &[TabInfo]) -> String {
    let open = if tabs.is_empty() {
        "no Project is open".to_string()
    } else {
        let list: Vec<String> = tabs
            .iter()
            .map(|t| {
                format!(
                    "`{}` ({}{}{})",
                    t.name,
                    t.folder.display(),
                    if t.active { ", active" } else { "" },
                    if t.dirty { ", unsaved" } else { "" },
                )
            })
            .collect();
        format!("the open tabs are {}", list.join("; "))
    };
    format!(
        "no open tab holds the Project `{}`: {open}. Name one of these folders as `project`, \
         leave `project` out to act on the active tab, or open it first with open_project",
        folder.display()
    )
}

// ---------------------------------------------------------------------------------------------
// The protocol.
// ---------------------------------------------------------------------------------------------

/// One request to the window. Paths should be absolute: the window's working directory is not
/// the client's.
///
/// A request that acts on a Project carries an optional `project`, the folder of the tab to act
/// on: none means the active tab (so a client that never heard of the field keeps working), and a
/// request on a background tab applies to that tab's History without showing it. A folder that no
/// tab holds is an error that lists the open tabs. A request that acts on one Figure (`state`,
/// `apply`, `view`, `detect_axes`, `image_colours`, `export`, `export_csv`) carries an optional
/// `figure` too, an index or a slug: none means the Figure the window shows, and a named one is
/// acted on without being shown. A Figure the Project does not have is an error that lists the
/// Figures. Both fields are left out of the wire when none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Who are you? Answered by [`Reply::Hello`]; [`Remote`] sends it on every connection.
    Hello,
    /// Open a Project folder in the window ([`Reply::Project`]).
    OpenProject { folder: PathBuf },
    /// Create a Project folder from an image inside `parent` and open it ([`Reply::Project`]).
    NewProject { image: PathBuf, parent: PathBuf },
    /// The tabs that hold a Project ([`Reply::Tabs`]).
    ListTabs,
    /// A tab's Project ([`Reply::Project`]).
    State {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// Apply one Operation as one undo step ([`Reply::Outcome`]).
    Apply {
        op: Operation,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// The Figures of a Project ([`Reply::Figures`]).
    ListFigures {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
    /// Add a Figure from an image file, as one undo step ([`Reply::FigureAdded`]); `name` is its
    /// metadata `figure`. The window keeps showing the Figure it showed.
    AddFigure {
        image: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
    /// Render the Agent view ([`Reply::View`]); the tab is the request's `project`.
    View(ViewRequest),
    /// Axis detection in `region`, else the Crop region, else the whole image ([`Reply::Axes`]).
    DetectAxes {
        region: Option<CropRegion>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// The saturated colours in `region`, else the Crop region, else the whole image
    /// ([`Reply::Colours`]).
    ImageColours {
        region: Option<CropRegion>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// One undo step ([`Reply::Step`]).
    Undo {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
    /// One redo step ([`Reply::Step`]).
    Redo {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
    /// Write the Project files ([`Reply::Saved`]), refused when they changed on disk.
    Save {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
    /// Write the Export and the Overlay of a Figure ([`Reply::Exported`]).
    Export {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// Write the CSV of a Figure in `layout`, beside its Export ([`Reply::CsvExported`]).
    ExportCsv {
        #[serde(default)]
        layout: CsvLayout,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure: Option<FigureRef>,
    },
    /// Export every calibrated Figure with Points into `folder` ([`Reply::AllExported`]).
    ExportAll {
        folder: PathBuf,
        #[serde(default)]
        layout: CsvLayout,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<PathBuf>,
    },
}

/// The window's answer to one [`Request`]: the result its request names, or an error message
/// meant for the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Hello(Hello),
    /// Boxed: by far the largest result.
    Project(Box<ProjectInfo>),
    Tabs(Vec<TabInfo>),
    Figures(Vec<FigureInfo>),
    FigureAdded(Box<FigureAdded>),
    Outcome(OpOutcome),
    View(View),
    Axes(DetectedAxes),
    Colours(Vec<[u8; 3]>),
    Step(Step),
    Saved(Saved),
    Exported(Exported),
    CsvExported(ExportedCsv),
    AllExported(ExportedAll),
    Error(String),
}

impl Reply {
    /// The variant's name, as on the wire.
    fn name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Project(_) => "project",
            Self::Tabs(_) => "tabs",
            Self::Figures(_) => "figures",
            Self::FigureAdded(_) => "figure_added",
            Self::Outcome(_) => "outcome",
            Self::View(_) => "view",
            Self::Axes(_) => "axes",
            Self::Colours(_) => "colours",
            Self::Step(_) => "step",
            Self::Saved(_) => "saved",
            Self::Exported(_) => "exported",
            Self::CsvExported(_) => "csv_exported",
            Self::AllExported(_) => "all_exported",
            Self::Error(_) => "error",
        }
    }

    /// The message of an error reply, or a note that this reply was not the one expected.
    fn into_error(self) -> String {
        match self {
            Self::Error(message) => message,
            other => format!(
                "the digiplot window sent an unexpected `{}` reply; use digiplot and digiplot-mcp \
                 from the same build",
                other.name()
            ),
        }
    }
}

/// Write `value` as one JSON line and flush it.
fn write_line(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
    line.push(b'\n');
    out.write_all(&line)?;
    out.flush()
}

// ---------------------------------------------------------------------------------------------
// The window's side.
// ---------------------------------------------------------------------------------------------

/// Bind the Control port on 127.0.0.1 only (never on another interface).
pub fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

/// Answer clients on `listener` from background threads, for as long as the process runs: one
/// client at a time (a second one gets an error reply and is closed), each request line answered
/// by `handle`'s reply line. The first request must be [`Request::Hello`]; a first request of
/// another kind, or a line that is not a [`Request`], gets an error reply and closes the
/// connection.
pub fn serve<H>(listener: TcpListener, handle: H) -> thread::JoinHandle<()>
where
    H: Fn(Request) -> Reply + Send + Sync + 'static,
{
    let handle = Arc::new(handle);
    let busy = Arc::new(AtomicBool::new(false));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                Err(_) => {
                    // A failed accept (the client gave up, no descriptors left): try again soon.
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };
            if busy.swap(true, Ordering::SeqCst) {
                thread::spawn(move || refuse_busy(stream));
                continue;
            }
            let (handle, busy) = (Arc::clone(&handle), Arc::clone(&busy));
            thread::spawn(move || {
                serve_client(stream, &*handle);
                busy.store(false, Ordering::SeqCst);
            });
        }
    })
}

/// Answer one client's request lines until it disconnects.
fn serve_client(stream: TcpStream, handle: &dyn Fn(Request) -> Reply) {
    let _ = stream.set_nodelay(true);
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    // A client must open with `hello`, and any line that is not a Request ends the connection:
    // a web page can POST to 127.0.0.1 without a preflight, but its first line is an HTTP
    // request line, so it can never smuggle Requests in through its body.
    let mut greeted = false;
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let request = match serde_json::from_str::<Request>(&line) {
            Ok(request) => request,
            Err(e) => {
                let _ = write_line(
                    &mut out,
                    &Reply::Error(format!(
                        "not a digiplot control request ({e}); the connection is closed. Open \
                         with {{\"request\": \"hello\"}}, then send one JSON request per line"
                    )),
                );
                break;
            }
        };
        if !greeted && request != Request::Hello {
            let _ = write_line(
                &mut out,
                &Reply::Error(
                    "the first request must be {\"request\": \"hello\"}; the connection is closed"
                        .to_string(),
                ),
            );
            break;
        }
        greeted = true;
        if write_line(&mut out, &handle(request)).is_err() {
            break;
        }
    }
    let _ = out.shutdown(Shutdown::Both);
}

/// Tell a second client that the port is taken. Its first request is read before the error is
/// written and the rest drained after, so closing does not reset the connection and lose the
/// error line.
fn refuse_busy(stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    let _ = write_line(&mut out, &Reply::Error(BUSY.to_string()));
    let _ = out.shutdown(Shutdown::Write);
    let _ = io::copy(&mut reader, &mut io::sink());
}

// ---------------------------------------------------------------------------------------------
// The client's side.
// ---------------------------------------------------------------------------------------------

/// Why an exchange with the window failed.
enum Failure {
    Io(io::Error),
    /// The window closed the connection before replying.
    Closed,
    /// No reply within the timeout.
    Timeout,
    /// The reply line is not a [`Reply`].
    NotAReply,
}

/// One connection to a window.
struct Connection {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Connection {
    fn open(port: u16, timeout: Duration) -> io::Result<Self> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT.min(timeout))?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        stream.set_nodelay(true)?;
        let writer = stream.try_clone()?;
        Ok(Self {
            reader: BufReader::new(stream),
            writer,
        })
    }

    fn exchange(&mut self, request: &Request) -> Result<Reply, Failure> {
        write_line(&mut self.writer, request).map_err(|e| match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => Failure::Timeout,
            _ => Failure::Io(e),
        })?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Err(Failure::Closed),
            Ok(_) => serde_json::from_str(&line).map_err(|_| Failure::NotAReply),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Err(Failure::Timeout)
            }
            Err(e) => Err(Failure::Io(e)),
        }
    }

    /// False when the window closed this connection since (it was restarted or closed), or sent
    /// something nobody asked for: then a new connection is needed.
    fn is_alive(&self) -> bool {
        if !self.reader.buffer().is_empty() {
            return false;
        }
        let stream = self.reader.get_ref();
        if stream.set_nonblocking(true).is_err() {
            return false;
        }
        let mut byte = [0u8; 1];
        let alive =
            matches!(stream.peek(&mut byte), Err(e) if e.kind() == io::ErrorKind::WouldBlock);
        stream.set_nonblocking(false).is_ok() && alive
    }
}

/// The client of a window's Control port: each method sends one [`Request`] and returns its
/// result, or a message for the agent (nothing listens, no reply in time, the window's refusal).
///
/// It connects on first use and again after a lost connection, greeting the window with
/// [`Request::Hello`] each time. A request that times out drops the connection (a late reply
/// would otherwise answer the next request); the message says the request may still be applied.
pub struct Remote {
    port: u16,
    timeout: Duration,
    connection: Option<Connection>,
}

/// The result variant `$variant` of a reply, else its error message.
macro_rules! expect {
    ($reply:expr, $variant:ident) => {
        match $reply {
            Reply::$variant(value) => Ok(value),
            other => Err(other.into_error()),
        }
    };
}

/// A path made absolute in the client's working directory, which the window does not share.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

impl Remote {
    /// A client of the window on 127.0.0.1:`port`, waiting [`DEFAULT_TIMEOUT`] for replies. Does
    /// not connect yet.
    pub fn new(port: u16) -> Self {
        Self::with_timeout(port, DEFAULT_TIMEOUT)
    }

    /// Like [`Remote::new`], waiting `timeout` for each reply.
    pub fn with_timeout(port: u16, timeout: Duration) -> Self {
        Self {
            port,
            timeout,
            connection: None,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Send one request and wait for its reply, connecting first when needed.
    pub fn call(&mut self, request: &Request) -> Result<Reply, String> {
        let (port, timeout) = (self.port, self.timeout);
        let connection = self.connect()?;
        match connection.exchange(request) {
            Ok(Reply::Error(message)) => Ok(Reply::Error(older_window_hint(message))),
            Ok(reply) => Ok(reply),
            Err(failure) => {
                self.connection = None;
                Err(describe(failure, port, timeout))
            }
        }
    }

    fn connect(&mut self) -> Result<&mut Connection, String> {
        if self.connection.as_ref().is_some_and(|c| !c.is_alive()) {
            self.connection = None;
        }
        if let Some(connection) = self.connection.take() {
            return Ok(self.connection.insert(connection));
        }
        let port = self.port;
        let mut connection = Connection::open(port, self.timeout).map_err(|e| match e.kind() {
            io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut => format!(
                "no digiplot window listens on 127.0.0.1:{port}: start one with \
                 `digiplot --control {port}` (add a Project folder to open it at start), then \
                 call this tool again"
            ),
            _ => format!("cannot reach a digiplot window on 127.0.0.1:{port}: {e}"),
        })?;
        match connection.exchange(&Request::Hello) {
            Ok(Reply::Hello(hello)) if hello.app == APP && hello.protocol == PROTOCOL => {}
            Ok(Reply::Hello(hello)) if hello.app == APP => {
                return Err(format!(
                    "the digiplot window on port {port} (version {}) speaks control protocol {}, \
                     this client speaks {PROTOCOL}: use digiplot and digiplot-mcp from the same \
                     build",
                    hello.version, hello.protocol
                ));
            }
            Ok(Reply::Error(message)) => return Err(message),
            Ok(_) | Err(Failure::NotAReply) => return Err(not_digiplot(port)),
            // Nothing of the caller's was sent yet: say so, rather than "may still be applied".
            Err(Failure::Timeout) => {
                return Err(format!(
                    "the digiplot window on port {port} did not answer within {} s (it may be \
                     busy, e.g. showing the user a dialog); nothing was sent: call again",
                    self.timeout.as_secs_f64()
                ));
            }
            Err(failure) => return Err(describe(failure, port, self.timeout)),
        }
        Ok(self.connection.insert(connection))
    }

    /// Open a Project folder in the window.
    pub fn open_project(&mut self, folder: &Path) -> Result<ProjectInfo, String> {
        let folder = absolute(folder);
        expect!(self.call(&Request::OpenProject { folder })?, Project).map(|p| *p)
    }

    /// Create a Project from an image inside `parent` and open it in the window.
    pub fn new_project(&mut self, image: &Path, parent: &Path) -> Result<ProjectInfo, String> {
        let (image, parent) = (absolute(image), absolute(parent));
        expect!(self.call(&Request::NewProject { image, parent })?, Project).map(|p| *p)
    }

    /// The tabs of the window that hold a Project.
    pub fn list_tabs(&mut self) -> Result<Vec<TabInfo>, String> {
        expect!(self.call(&Request::ListTabs)?, Tabs)
    }

    /// The Project of the tab holding `project`, else of the active tab.
    pub fn state(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> Result<ProjectInfo, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(self.call(&Request::State { project, figure })?, Project).map(|p| *p)
    }

    /// The Figures of the Project of the tab holding `project`, else of the active tab.
    pub fn list_figures(&mut self, project: Option<&Path>) -> Result<Vec<FigureInfo>, String> {
        let project = project.map(absolute);
        expect!(self.call(&Request::ListFigures { project })?, Figures)
    }

    /// Add a Figure from an image file to the Project of the tab holding `project`, else of the
    /// active tab (one undo step; the window keeps showing the Figure it showed).
    pub fn add_figure(
        &mut self,
        project: Option<&Path>,
        image: &Path,
        name: Option<&str>,
    ) -> Result<FigureAdded, String> {
        let (project, image) = (project.map(absolute), absolute(image));
        let name = name.map(str::to_string);
        expect!(
            self.call(&Request::AddFigure {
                image,
                name,
                project
            })?,
            FigureAdded
        )
        .map(|a| *a)
    }

    /// Apply one Operation in the window, as one undo step of the tab holding `project`, else of
    /// the active tab.
    pub fn apply(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        op: Operation,
    ) -> Result<OpOutcome, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(
            self.call(&Request::Apply {
                op,
                project,
                figure
            })?,
            Outcome
        )
    }

    /// Render the Agent view of the tab named by `request.project`, else of the active tab.
    pub fn view(&mut self, mut request: ViewRequest) -> Result<View, String> {
        request.project = request.project.as_deref().map(absolute);
        expect!(self.call(&Request::View(request))?, View)
    }

    pub fn detect_axes(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> Result<DetectedAxes, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(
            self.call(&Request::DetectAxes {
                region,
                project,
                figure
            })?,
            Axes
        )
    }

    pub fn image_colours(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> Result<Vec<[u8; 3]>, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(
            self.call(&Request::ImageColours {
                region,
                project,
                figure
            })?,
            Colours
        )
    }

    pub fn undo(&mut self, project: Option<&Path>) -> Result<Step, String> {
        let project = project.map(absolute);
        expect!(self.call(&Request::Undo { project })?, Step)
    }

    pub fn redo(&mut self, project: Option<&Path>) -> Result<Step, String> {
        let project = project.map(absolute);
        expect!(self.call(&Request::Redo { project })?, Step)
    }

    pub fn save(&mut self, project: Option<&Path>) -> Result<Saved, String> {
        let project = project.map(absolute);
        expect!(self.call(&Request::Save { project })?, Saved)
    }

    pub fn export(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> Result<Exported, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(self.call(&Request::Export { project, figure })?, Exported)
    }

    /// Write the CSV of a Figure, in `layout`, beside its Export.
    pub fn export_csv(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        layout: CsvLayout,
    ) -> Result<ExportedCsv, String> {
        let (project, figure) = (project.map(absolute), figure.cloned());
        expect!(
            self.call(&Request::ExportCsv {
                layout,
                project,
                figure
            })?,
            CsvExported
        )
    }

    /// Export every calibrated Figure with Points into `folder`.
    pub fn export_all(
        &mut self,
        project: Option<&Path>,
        folder: &Path,
        layout: CsvLayout,
    ) -> Result<ExportedAll, String> {
        let (project, folder) = (project.map(absolute), absolute(folder));
        expect!(
            self.call(&Request::ExportAll {
                folder,
                layout,
                project
            })?,
            AllExported
        )
    }
}

/// A window that does not know a request or field of this client (`list_tabs`, `project`,
/// `figure`, `list_figures`...) refuses it as "not a digiplot control request"; say that the window
/// is older, not the request wrong. Any other message is returned as it is.
fn older_window_hint(message: String) -> String {
    const KNOWN_LATER: [&str; 7] = [
        "list_tabs",
        "`project`",
        "`figure`",
        "list_figures",
        "add_figure",
        "export_csv",
        "export_all",
    ];
    if message.starts_with("not a digiplot control request")
        && KNOWN_LATER.iter().any(|name| message.contains(name))
    {
        format!(
            "{message}. The digiplot window is probably older than this digiplot-mcp (it does not \
             know list_tabs, list_figures, add_figure, export_csv, export_all or the `project` \
             and `figure` arguments): restart the window from the same build as digiplot-mcp"
        )
    } else {
        message
    }
}

fn not_digiplot(port: u16) -> String {
    format!(
        "the program listening on 127.0.0.1:{port} is not a digiplot window (its reply was not \
         understood): start digiplot with `--control <port>` on a free port and connect to that"
    )
}

/// The agent's message for a failed exchange; the connection is dropped after it.
fn describe(failure: Failure, port: u16, timeout: Duration) -> String {
    match failure {
        Failure::Timeout => format!(
            "no reply from the digiplot window on port {port} within {} s (it may be busy, e.g. \
             showing the user a dialog). The request may still be applied there: check with \
             project_state before repeating it",
            timeout.as_secs_f64()
        ),
        Failure::Closed => format!(
            "the digiplot window on port {port} closed the connection (was it closed?). Start it \
             again with `digiplot --control {port}` if needed, then check with project_state"
        ),
        Failure::NotAReply => not_digiplot(port),
        Failure::Io(e) => format!(
            "lost the connection to the digiplot window on port {port} ({e}); call again to \
             reconnect, and check with project_state whether the request was applied"
        ),
    }
}

/// Serialise and deserialise bytes as standard base64 text.
mod base64_bytes {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::CalibrationPoint;
    use crate::ops::ColourSpec;
    use crate::project::Project;
    use crate::trace::TraceKind;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    fn request(value: serde_json::Value) -> Result<Request, String> {
        serde_json::from_value(value).map_err(|e| e.to_string())
    }

    #[test]
    fn requests_are_one_object_with_a_request_tag() {
        let line = serde_json::to_string(&Request::Apply {
            op: Operation::AddDataset {
                name: "OH".into(),
                colour: Some(ColourSpec::Hex("#e6194b".into())),
            },
            project: None,
            figure: None,
        })
        .unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&line).unwrap(),
            json!({"request": "apply", "op": {"op": "add_dataset", "name": "OH", "colour": "#e6194b"}})
        );
        assert_eq!(
            request(json!({"request": "state"})),
            Ok(Request::State {
                project: None,
                figure: None
            })
        );
        assert_eq!(
            request(json!({"request": "view", "zoom": 4})),
            Ok(Request::View(ViewRequest {
                zoom: Some(4.0),
                ..ViewRequest::default()
            }))
        );
        assert_eq!(
            request(json!({"request": "detect_axes"})),
            Ok(Request::DetectAxes {
                region: None,
                project: None,
                figure: None
            })
        );
        let every = [
            Request::Hello,
            Request::OpenProject {
                folder: "a.digiplot".into(),
            },
            Request::NewProject {
                image: "a.png".into(),
                parent: ".".into(),
            },
            Request::ListTabs,
            Request::State {
                project: None,
                figure: None,
            },
            Request::State {
                project: Some("a.digiplot".into()),
                figure: Some("fig-2".into()),
            },
            Request::ListFigures { project: None },
            Request::AddFigure {
                image: "b.png".into(),
                name: Some("Fig. 2".into()),
                project: Some("a.digiplot".into()),
            },
            Request::Apply {
                op: Operation::AutoTrace {
                    dataset: 0.into(),
                    kind: TraceKind::Line,
                    n: Some(12),
                    metric: None,
                    tolerance: None,
                    replace: true,
                    sampling: crate::LineSampling::default(),
                    follow_hidden: None,
                },
                project: Some("b.digiplot".into()),
                figure: Some(1.into()),
            },
            Request::View(ViewRequest::default()),
            Request::View(ViewRequest {
                project: Some("b.digiplot".into()),
                figure: Some("fig-2".into()),
                ..ViewRequest::default()
            }),
            Request::DetectAxes {
                region: Some(CropRegion::new(1.0, 2.0, 3.0, 4.0).unwrap()),
                project: None,
                figure: Some(0.into()),
            },
            Request::ImageColours {
                region: None,
                project: Some("b.digiplot".into()),
                figure: None,
            },
            Request::Undo { project: None },
            Request::Redo { project: None },
            Request::Save { project: None },
            Request::Export {
                project: Some("b.digiplot".into()),
                figure: Some("fig-2".into()),
            },
            Request::ExportCsv {
                layout: CsvLayout::Wpd,
                project: None,
                figure: Some(1.into()),
            },
            Request::ExportAll {
                folder: "out".into(),
                layout: CsvLayout::Long,
                project: Some("b.digiplot".into()),
            },
        ];
        for r in every {
            let line = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r, "{line}");
        }
        // `project` and `figure` are left out when none, so a window older than the fields reads
        // the request; and a request without them (an old client) acts on the active tab, on the
        // Figure it shows.
        for (r, wire) in [
            (
                Request::State {
                    project: None,
                    figure: None,
                },
                json!({"request": "state"}),
            ),
            (
                Request::State {
                    project: None,
                    figure: Some("fig-2".into()),
                },
                json!({"request": "state", "figure": "fig-2"}),
            ),
            (
                Request::Apply {
                    op: Operation::ClearCrop,
                    project: None,
                    figure: Some(1.into()),
                },
                json!({"request": "apply", "op": {"op": "clear_crop"}, "figure": 1}),
            ),
            (
                Request::ExportCsv {
                    layout: CsvLayout::Long,
                    project: None,
                    figure: None,
                },
                json!({"request": "export_csv", "layout": "long"}),
            ),
            (Request::Undo { project: None }, json!({"request": "undo"})),
            (
                Request::View(ViewRequest::default()),
                json!({"request": "view", "region": null, "zoom": null, "max_size": null,
                       "zones_of": null}),
            ),
            (
                Request::Save {
                    project: Some("a.digiplot".into()),
                },
                json!({"request": "save", "project": "a.digiplot"}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&r).unwrap(), wire);
            assert_eq!(request(wire), Ok(r));
        }
        assert_eq!(
            request(json!({"request": "apply", "op": {"op": "clear_crop"}})),
            Ok(Request::Apply {
                op: Operation::ClearCrop,
                project: None,
                figure: None
            })
        );
        // The older client's requests, written before `figure` and the Figure requests existed,
        // still parse; the new ones take their defaults.
        for old in [
            json!({"request": "state", "project": "a.digiplot"}),
            json!({"request": "view", "region": null, "zoom": null, "max_size": null,
                   "zones_of": null, "project": "a.digiplot"}),
            json!({"request": "export"}),
            json!({"request": "image_colours", "region": null}),
        ] {
            assert!(request(old.clone()).is_ok(), "{old}");
        }
        assert_eq!(
            request(json!({"request": "export_csv"})),
            Ok(Request::ExportCsv {
                layout: CsvLayout::Long,
                project: None,
                figure: None
            })
        );
        let err = request(json!({"request": "fly"})).unwrap_err();
        assert!(err.contains("unknown variant `fly`"), "{err}");
        let err = request(json!({"request": "detect_axes", "regoin": null})).unwrap_err();
        assert!(err.contains("regoin"), "{err}");
    }

    #[test]
    fn a_remote_lists_tabs_and_sends_each_project_as_an_absolute_path() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let port = listen(move |request| {
            log.lock().unwrap().push(request.clone());
            echo_state(request)
        });
        let mut remote = Remote::new(port);
        let tabs = remote.list_tabs().unwrap();
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].active && !tabs[0].dirty && tabs[0].name == "a");
        // A named Project is made absolute (the window's working directory is not ours).
        remote
            .state(Some(Path::new("rel.digiplot")), Some(&"fig-2".into()))
            .unwrap_err();
        remote
            .view(ViewRequest {
                project: Some("rel.digiplot".into()),
                ..ViewRequest::default()
            })
            .unwrap_err();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[1], Request::ListTabs);
        match (&seen[2], &seen[3]) {
            (
                Request::State {
                    project: Some(state),
                    figure: Some(FigureRef::Slug(slug)),
                },
                Request::View(ViewRequest {
                    project: Some(view),
                    ..
                }),
            ) => {
                assert_eq!(slug, "fig-2");
                assert!(state.is_absolute() && state.ends_with("rel.digiplot"));
                assert!(view.is_absolute() && view.ends_with("rel.digiplot"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_older_window_refusing_list_tabs_or_project_is_named_as_older() {
        // What a window without the field says (it denies unknown fields and closes).
        let port = listen(|request| {
            match request {
            Request::Hello => Reply::Hello(Hello::this()),
            _ => Reply::Error(
                "not a digiplot control request (unknown variant `list_tabs`); the connection is closed"
                    .into(),
            ),
        }
        });
        let err = Remote::new(port).list_tabs().unwrap_err();
        assert!(
            err.contains("unknown variant `list_tabs`")
                && err.contains("older than this digiplot-mcp")
                && err.contains("same build"),
            "{err}"
        );
        // Another refusal, or another message, is passed on as it is.
        assert_eq!(
            older_window_hint("not a digiplot control request (unknown variant `fly`)".into()),
            "not a digiplot control request (unknown variant `fly`)"
        );
        assert_eq!(
            older_window_hint("nothing to undo".into()),
            "nothing to undo"
        );
    }

    #[test]
    fn an_unknown_project_error_lists_the_open_tabs() {
        let tab = |name: &str, active, dirty| TabInfo {
            folder: format!("/w/{name}.digiplot").into(),
            name: name.into(),
            active,
            dirty,
        };
        let err = unknown_project(
            Path::new("/w/c.digiplot"),
            &[tab("a", false, true), tab("b", true, false)],
        );
        assert!(
            err.contains("`/w/c.digiplot`")
                && err.contains("`a` (/w/a.digiplot, unsaved)")
                && err.contains("`b` (/w/b.digiplot, active)")
                && err.contains("open_project"),
            "{err}"
        );
        let err = unknown_project(Path::new("/w/c.digiplot"), &[]);
        assert!(err.contains("no Project is open"), "{err}");
    }

    #[test]
    fn replies_round_trip_and_the_png_is_base64() {
        let view = Reply::View(View {
            png: vec![137, 80, 78, 71, 0, 255],
            info: AgentViewInfo {
                x: 0,
                y: 0,
                width: 2,
                height: 1,
                scale: 1.0,
                grid_step: 10,
                output_width: 2,
                output_height: 1,
            },
        });
        let line = serde_json::to_string(&view).unwrap();
        assert!(line.contains("\"png\":\"iVBORwD/\""), "{line}");
        assert_eq!(serde_json::from_str::<Reply>(&line).unwrap(), view);
        let error = Reply::Error("nothing to undo".into());
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({"error": "nothing to undo"})
        );
        let mut history = History::new(Project::new("fig"));
        history
            .edit_figure(0, |f| f.add_dataset("OH").map(|_| ()))
            .unwrap();
        let info = ProjectInfo {
            unsaved: true,
            ..ProjectInfo::new(Path::new("/x/fig.digiplot"), &history, 0).unwrap()
        };
        let reply = Reply::Project(Box::new(info));
        let value = serde_json::to_value(&reply).unwrap();
        assert_eq!(value["project"]["unsaved"], true);
        assert_eq!(value["project"]["datasets"][0]["name"], "OH");
        assert_eq!(serde_json::from_value::<Reply>(value).unwrap(), reply);
        // `unsaved` is left out when false (Headless mode never sets it).
        let saved = ProjectInfo::new(Path::new("f"), &history, 0).unwrap();
        assert!(
            serde_json::to_value(&saved)
                .unwrap()
                .get("unsaved")
                .is_none()
        );
    }

    /// A listener on a free port serving `handle`; returns its port.
    fn listen(handle: impl Fn(Request) -> Reply + Send + Sync + 'static) -> u16 {
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener, handle);
        port
    }

    /// A port nothing listens on (bound, then released).
    fn free_port() -> u16 {
        bind(0).unwrap().local_addr().unwrap().port()
    }

    fn echo_state(request: Request) -> Reply {
        match request {
            Request::Hello => Reply::Hello(Hello::this()),
            Request::State { .. } => Reply::Error("no Project open".into()),
            Request::ListTabs => Reply::Tabs(vec![TabInfo {
                folder: "/w/a.digiplot".into(),
                name: "a".into(),
                active: true,
                dirty: false,
            }]),
            Request::Undo { .. } => Reply::Step(Step {
                message: "undid".into(),
                can_undo: false,
                can_redo: true,
            }),
            other => Reply::Error(format!("unexpected {other:?}")),
        }
    }

    #[test]
    fn nothing_listening_says_how_to_start_the_window() {
        let port = free_port();
        let err = Remote::new(port).state(None, None).unwrap_err();
        assert!(
            err.contains(&format!("digiplot --control {port}")) && err.contains("no digiplot"),
            "{err}"
        );
    }

    #[test]
    fn a_remote_gets_typed_results_and_the_windows_errors() {
        let port = listen(echo_state);
        let mut remote = Remote::new(port);
        assert_eq!(remote.state(None, None).unwrap_err(), "no Project open");
        let step = remote.undo(None).unwrap();
        assert!(step.can_redo);
        // A reply of the wrong kind is named, not misread.
        let err = remote.redo(None).unwrap_err();
        assert!(err.contains("unexpected"), "{err}");
    }

    /// Connect, send `text`, and read every reply line until the window closes the connection.
    fn exchange_raw(port: u16, text: &str) -> Vec<String> {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut out = stream.try_clone().unwrap();
        out.write_all(text.as_bytes()).unwrap();
        BufReader::new(stream)
            .lines()
            .map_while(Result::ok)
            .collect()
    }

    #[test]
    fn a_bad_line_gets_an_error_reply_and_the_connection_is_closed() {
        let port = listen(echo_state);
        let replies = exchange_raw(
            port,
            "{\"request\": \"hello\"}\nhello?\n{\"request\": \"undo\"}\n",
        );
        assert_eq!(replies.len(), 2, "{replies:?}");
        let hello: Reply = serde_json::from_str(&replies[0]).unwrap();
        assert_eq!(hello, Reply::Hello(Hello::this()));
        let error: Reply = serde_json::from_str(&replies[1]).unwrap();
        let error = error.into_error();
        assert!(error.contains("not a digiplot control request"), "{error}");
        assert!(error.contains("closed"), "{error}");
    }

    #[test]
    fn a_client_must_open_with_hello() {
        let port = listen(echo_state);
        let replies = exchange_raw(port, "{\"request\": \"undo\"}\n{\"request\": \"hello\"}\n");
        assert_eq!(replies.len(), 1, "{replies:?}");
        let error: Reply = serde_json::from_str(&replies[0]).unwrap();
        assert!(error.into_error().contains("first request must be"));
    }

    #[test]
    fn a_browser_post_cannot_smuggle_requests_in_its_body() {
        let port = listen(echo_state);
        let body = "\n{\"request\": \"hello\"}\n{\"request\": \"undo\"}\n";
        let post = format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let replies = exchange_raw(port, &post);
        assert_eq!(
            replies.len(),
            1,
            "only the request line's refusal: {replies:?}"
        );
        let error: Reply = serde_json::from_str(&replies[0]).unwrap();
        assert!(
            error
                .into_error()
                .contains("not a digiplot control request")
        );
    }

    #[test]
    fn a_second_client_is_refused_until_the_first_leaves() {
        let port = listen(echo_state);
        let mut first = Remote::new(port);
        first.undo(None).unwrap();
        let mut second = Remote::new(port);
        let err = second.undo(None).unwrap_err();
        assert!(
            err.contains("busy") && err.contains("another client"),
            "{err}"
        );
        drop(first);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match second.undo(None) {
                Ok(_) => break,
                Err(e) if Instant::now() < deadline && e.contains("busy") => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => panic!("{e}"),
            }
        }
    }

    #[test]
    fn a_late_reply_times_out_drops_the_connection_and_the_next_call_reconnects() {
        let slow = Arc::new(AtomicUsize::new(0));
        let calls = Arc::clone(&slow);
        let port = listen(move |request| {
            if request == (Request::Undo { project: None })
                && calls.fetch_add(1, Ordering::SeqCst) == 0
            {
                thread::sleep(Duration::from_millis(800));
            }
            echo_state(request)
        });
        let mut remote = Remote::with_timeout(port, Duration::from_millis(200));
        let err = remote.undo(None).unwrap_err();
        assert!(
            err.contains("no reply") && err.contains("may still be applied"),
            "{err}"
        );
        // The window finishes the slow request, finds the client gone and serves the next one.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match remote.undo(None) {
                Ok(step) => {
                    assert_eq!(step.message, "undid");
                    break;
                }
                Err(e) if Instant::now() < deadline => {
                    assert!(e.contains("busy") || e.contains("no reply"), "{e}");
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => panic!("{e}"),
            }
        }
    }

    #[test]
    fn a_window_that_dropped_the_connection_is_reconnected_to() {
        // A raw window that closes every connection after one request: the client must notice
        // and greet a new connection instead of writing into the dead one.
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&served);
        thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let stream = stream.unwrap();
                let mut out = stream.try_clone().unwrap();
                let mut lines = BufReader::new(stream).lines();
                for _ in 0..2 {
                    let line = lines.next().unwrap().unwrap();
                    let request: Request = serde_json::from_str(&line).unwrap();
                    log.lock().unwrap().push(request.clone());
                    write_line(&mut out, &echo_state(request)).unwrap();
                }
                // Closed here, as a window that quit.
            }
        });
        let mut remote = Remote::new(port);
        remote.undo(None).unwrap();
        thread::sleep(Duration::from_millis(200));
        remote.undo(None).unwrap();
        assert_eq!(
            *served.lock().unwrap(),
            [
                Request::Hello,
                Request::Undo { project: None },
                Request::Hello,
                Request::Undo { project: None }
            ]
        );
    }

    #[test]
    fn something_else_on_the_port_is_named_as_not_digiplot() {
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut out = stream.try_clone().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            out.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").unwrap();
        });
        let err = Remote::new(port).state(None, None).unwrap_err();
        assert!(err.contains("not a digiplot window"), "{err}");
    }

    #[test]
    fn a_window_too_busy_to_greet_is_told_apart_from_a_lost_request() {
        let port = listen(|request| {
            thread::sleep(Duration::from_millis(600));
            echo_state(request)
        });
        let err = Remote::with_timeout(port, Duration::from_millis(150))
            .state(None, None)
            .unwrap_err();
        assert!(
            err.contains("did not answer") && err.contains("nothing was sent"),
            "{err}"
        );
    }

    #[test]
    fn a_view_renders_as_png_and_an_export_writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let image_path = dir.path().join("fig.png");
        image::RgbaImage::from_pixel(60, 40, image::Rgba([255, 255, 255, 255]))
            .save(&image_path)
            .unwrap();
        let (mut project, project_folder) = Project::create(&image_path, dir.path()).unwrap();
        let figure = &mut project.figures[0];
        let folder = figure.folder(&project_folder);
        let image = figure.load_image(&folder).unwrap().to_rgba8();
        let view = View::render(figure, &image, ViewRequest::default()).unwrap();
        assert_eq!(&view.png[1..4], b"PNG");
        assert_eq!((view.info.width, view.info.height), (60, 40));
        let err = View::render(
            figure,
            &image,
            ViewRequest {
                zoom: Some(-1.0),
                ..ViewRequest::default()
            },
        )
        .unwrap_err();
        assert!(err.starts_with("no view"), "{err}");

        assert!(
            Exported::write(figure, &folder)
                .unwrap_err()
                .contains("cannot export")
        );
        let p = |px, py, value| CalibrationPoint { px, py, value };
        for (slot, point) in [
            (crate::CalibrationSlot::X1, p(0.0, 40.0, 0.0)),
            (crate::CalibrationSlot::X2, p(60.0, 40.0, 6.0)),
            (crate::CalibrationSlot::Y1, p(0.0, 40.0, 0.0)),
            (crate::CalibrationSlot::Y2, p(0.0, 0.0, 4.0)),
        ] {
            figure.calibration.set_point(slot, point).unwrap();
        }
        let d = figure.add_dataset("OH").unwrap();
        figure.add_point(d, 30.0, 20.0).unwrap();
        let exported = Exported::write(figure, &folder).unwrap();
        assert!(exported.export.is_file() && exported.overlay.is_file());
        assert!(
            exported
                .digitise_command
                .starts_with("literarthur digitise")
        );
    }

    fn write_png(path: &Path, width: u32, height: u32) {
        image::RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn a_figure_is_added_from_a_file_in_one_undo_step_with_the_shared_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fig 3.png");
        write_png(&src, 40, 30);
        let (mut file, project) = ProjectFile::create(&src, tmp.path()).unwrap();
        let mut history = History::new(project);
        ops::set_shared_field(&mut history, MetaField::Paper, "Doe2020").unwrap();
        let second = tmp.path().join("second.png");
        write_png(&second, 20, 10);

        let steps = |h: &History| {
            let mut copy = h.clone();
            let mut n = 0;
            while copy.undo() {
                n += 1;
            }
            n
        };
        let before = steps(&history);
        let added = add_figure_from_file(&mut file, &mut history, &second, Some("Fig. 2"), Some(0))
            .unwrap();
        assert_eq!(steps(&history), before + 1, "one undo step");
        assert_eq!(
            (added.figure.index, added.figure.slug.as_str()),
            (1, "second")
        );
        assert!(
            !added.figure.active,
            "the Figure the window shows is Figure 0"
        );
        assert_eq!(added.figure.name.as_deref(), Some("Fig. 2"));
        assert_eq!(added.metadata.paper.as_deref(), Some("Doe2020"));
        assert!(file.has_images(history.project()));

        // A bad name or image is refused and adds nothing.
        let count = history.project().figures.len();
        let err = add_figure_from_file(
            &mut file,
            &mut history,
            &tmp.path().join("nope.png"),
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("nope.png"), "{err}");
        assert_eq!(history.project().figures.len(), count);
    }

    #[test]
    fn export_csv_and_export_all_write_files_and_say_what_was_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fig.png");
        write_png(&src, 40, 30);
        let (mut file, project) = ProjectFile::create(&src, tmp.path()).unwrap();
        let mut history = History::new(project);
        let other = tmp.path().join("other.png");
        write_png(&other, 40, 30);
        add_figure_from_file(&mut file, &mut history, &other, None, None).unwrap();
        file.save_checked(history.project()).unwrap();

        // Nothing is calibrated: nothing to export, and the reasons are given.
        let err = ExportedAll::write(
            history.project(),
            file.folder(),
            &tmp.path().join("out"),
            CsvLayout::Long,
        )
        .unwrap_err();
        assert!(err.contains("not calibrated"), "{err}");
        let err = ExportedCsv::write(
            &history.project().figures[0],
            &file.figure_folder(&history.project().figures[0]),
            CsvLayout::Long,
        )
        .unwrap_err();
        assert!(!err.is_empty());

        // Figure 1 is calibrated and has a Point.
        let p = |px, py, value| CalibrationPoint { px, py, value };
        ops::apply(
            &mut history,
            1,
            Operation::SetCalibration {
                x1: p(0.0, 30.0, 0.0),
                x2: p(40.0, 30.0, 4.0),
                y1: p(0.0, 30.0, 0.0),
                y2: p(0.0, 0.0, 3.0),
                x_scale: None,
                y_scale: None,
                rotation_correction: None,
            },
        )
        .unwrap();
        ops::apply(
            &mut history,
            1,
            Operation::AddDataset {
                name: "OH".into(),
                colour: None,
            },
        )
        .unwrap();
        ops::apply(
            &mut history,
            1,
            Operation::AddPoints {
                dataset: 0.into(),
                points: vec![crate::Point { px: 10.0, py: 20.0 }],
            },
        )
        .unwrap();
        let figure = &history.project().figures[1];
        let csv = ExportedCsv::write(figure, &file.figure_folder(figure), CsvLayout::Wpd).unwrap();
        assert!(
            csv.csv.is_file() && csv.csv.ends_with("other.csv"),
            "{:?}",
            csv.csv
        );
        assert_eq!(std::fs::read_to_string(&csv.csv).unwrap(), csv.text);
        assert!(csv.text.starts_with("OH,\nX,Y\n"), "{}", csv.text);

        let out = tmp.path().join("out");
        let all =
            ExportedAll::write(history.project(), file.folder(), &out, CsvLayout::Long).unwrap();
        assert_eq!(all.written.len(), 3);
        assert!(all.written.iter().all(|p| p.is_file()));
        assert_eq!(
            all.skipped,
            [SkippedFigure {
                figure: "fig".into(),
                reason: "not calibrated".into()
            }]
        );
    }
}
