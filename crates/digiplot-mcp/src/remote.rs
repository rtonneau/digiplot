//! Live mode: the tools drive a digiplot window through its Control port (ADR 0005).
//!
//! The executor is [`Remote`], the Control port client of `digiplot-core` (shared with the
//! window's own tests): every call is one JSON-line request to `digiplot --control <port>` on
//! 127.0.0.1, run there on the UI thread through the window's History, so each change is one undo
//! step the user sees, and the Project is saved by the `save` tool or the user. It connects on
//! first use, so this server may start before the window; a call with no window listening says
//! how to start one. Calls block (the tools run under a lock on a single-thread runtime), each
//! bounded by the reply timeout, so a hung window cannot hang the server.

use std::path::Path;

pub use digiplot_core::control::Remote;
use digiplot_core::control::{ExportedAll, ExportedCsv, FigureAdded};
use digiplot_core::{
    CropRegion, CsvLayout, DetectedAxes, FigureInfo, FigureRef, OpOutcome, Operation,
};

use crate::tools::{
    ExecResult, Executor, Exported, Mode, ProjectInfo, Saved, Step, TabInfo, View, ViewRequest,
};

// Each method calls Remote's inherent method of the same name (inherent methods come first).
impl Executor for Remote {
    fn mode(&self) -> Mode {
        Mode::Live { port: self.port() }
    }

    fn open_project(&mut self, folder: &Path) -> ExecResult<ProjectInfo> {
        Remote::open_project(self, folder)
    }

    fn new_project(&mut self, image: &Path, parent: &Path) -> ExecResult<ProjectInfo> {
        Remote::new_project(self, image, parent)
    }

    fn list_tabs(&mut self) -> ExecResult<Vec<TabInfo>> {
        Remote::list_tabs(self)
    }

    fn state(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> ExecResult<ProjectInfo> {
        Remote::state(self, project, figure)
    }

    fn list_figures(&mut self, project: Option<&Path>) -> ExecResult<Vec<FigureInfo>> {
        Remote::list_figures(self, project)
    }

    fn add_figure(
        &mut self,
        project: Option<&Path>,
        image: &Path,
        name: Option<&str>,
    ) -> ExecResult<FigureAdded> {
        Remote::add_figure(self, project, image, name)
    }

    fn apply(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        op: Operation,
    ) -> ExecResult<OpOutcome> {
        Remote::apply(self, project, figure, op)
    }

    fn view(&mut self, request: ViewRequest) -> ExecResult<View> {
        Remote::view(self, request)
    }

    fn detect_axes(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> ExecResult<DetectedAxes> {
        Remote::detect_axes(self, project, figure, region)
    }

    fn image_colours(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        region: Option<CropRegion>,
    ) -> ExecResult<Vec<[u8; 3]>> {
        Remote::image_colours(self, project, figure, region)
    }

    fn undo(&mut self, project: Option<&Path>) -> ExecResult<Step> {
        Remote::undo(self, project)
    }

    fn redo(&mut self, project: Option<&Path>) -> ExecResult<Step> {
        Remote::redo(self, project)
    }

    fn save(&mut self, project: Option<&Path>) -> ExecResult<Saved> {
        Remote::save(self, project)
    }

    fn export(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
    ) -> ExecResult<Exported> {
        Remote::export(self, project, figure)
    }

    fn export_csv(
        &mut self,
        project: Option<&Path>,
        figure: Option<&FigureRef>,
        layout: CsvLayout,
    ) -> ExecResult<ExportedCsv> {
        Remote::export_csv(self, project, figure, layout)
    }

    fn export_all(
        &mut self,
        project: Option<&Path>,
        folder: &Path,
        layout: CsvLayout,
    ) -> ExecResult<ExportedAll> {
        Remote::export_all(self, project, folder, layout)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use digiplot_core::control::{Hello, Reply, Request, bind, serve};
    use digiplot_core::{History, Project};
    use rmcp::ServerHandler as _;

    use super::*;
    use crate::tools::DigiplotMcp;

    /// A stand-in window on a free port: answers like a window with one Project open and records
    /// every request it gets. Returns the port and the record.
    fn window() -> (u16, Arc<Mutex<Vec<Request>>>) {
        let listener = bind(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        serve(listener, move |request| {
            log.lock().unwrap().push(request.clone());
            let mut history = History::new(Project::new("fig"));
            match request {
                Request::Hello => Reply::Hello(Hello::this()),
                Request::State { .. } | Request::OpenProject { .. } => {
                    Reply::Project(Box::new(ProjectInfo {
                        unsaved: true,
                        ..ProjectInfo::new(Path::new("/w/fig.digiplot"), &history, 0).unwrap()
                    }))
                }
                Request::Apply { op, .. } => match digiplot_core::apply(&mut history, 0, op) {
                    Ok(outcome) => Reply::Outcome(outcome),
                    Err(e) => Reply::Error(e.to_string()),
                },
                Request::Save { .. } => {
                    Reply::Error("refused: project.json changed on disk".into())
                }
                Request::ListTabs => Reply::Tabs(vec![TabInfo {
                    folder: "/w/fig.digiplot".into(),
                    name: "fig".into(),
                    active: true,
                    dirty: true,
                }]),
                other => Reply::Error(format!("not in this stand-in: {other:?}")),
            }
        });
        (port, seen)
    }

    #[test]
    fn the_executor_is_live_and_forwards_each_call_as_one_request() {
        let (port, seen) = window();
        let mut remote: Box<dyn Executor> = Box::new(Remote::new(port));
        assert_eq!(remote.mode(), Mode::Live { port });

        let info = remote.state(None, None).unwrap();
        assert!(info.unsaved);
        assert_eq!(info.state.name, "fig");
        let outcome = remote
            .apply(
                None,
                None,
                Operation::AddDataset {
                    name: "OH".into(),
                    colour: None,
                },
            )
            .unwrap();
        assert!(outcome.changed && outcome.dataset == Some(0));
        // The window's refusal reaches the agent as it is.
        assert!(remote.save(None).unwrap_err().contains("changed on disk"));
        // A relative folder is made absolute here: the window's working directory differs.
        remote.open_project(Path::new("rel.digiplot")).unwrap();
        // A named Project is forwarded as an absolute folder; none is left out of the request.
        let tabs = remote.list_tabs().unwrap();
        assert!(tabs[0].active && tabs[0].dirty && tabs[0].name == "fig");
        remote
            .state(Some(Path::new("rel.digiplot")), Some(&"fig-2".into()))
            .unwrap();

        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Request::Hello, "greets the window first");
        assert_eq!(
            seen[1],
            Request::State {
                project: None,
                figure: None
            }
        );
        assert!(matches!(seen[2], Request::Apply { .. }));
        assert_eq!(seen[3], Request::Save { project: None });
        match &seen[4] {
            Request::OpenProject { folder } => {
                assert!(folder.is_absolute(), "{}", folder.display());
                assert!(folder.ends_with("rel.digiplot"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(seen[5], Request::ListTabs);
        match &seen[6] {
            Request::State {
                project: Some(folder),
                figure: Some(figure),
            } => {
                assert!(folder.is_absolute() && folder.ends_with("rel.digiplot"));
                assert_eq!(figure, &FigureRef::from("fig-2"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(seen.len(), 7, "one connection, one request per call");
    }

    #[test]
    fn with_no_window_a_tool_says_how_to_start_one() {
        // A freed ephemeral port can be taken by a test running in parallel before we connect,
        // so try a few fresh ones: with no window on it, the error says how to start one.
        let (port, remote) = (0..5)
            .find_map(|_| {
                let port = bind(0).unwrap().local_addr().unwrap().port();
                let mut remote = Remote::new(port);
                let err = Executor::state(&mut remote, None, None).unwrap_err();
                err.contains(&format!("digiplot --control {port}"))
                    .then_some((port, Remote::new(port)))
            })
            .expect("no free port gave the 'start digiplot --control' error");
        // The server still starts (the window may come later) and says it is in Live mode.
        let instructions = DigiplotMcp::new(Box::new(remote))
            .get_info()
            .instructions
            .unwrap_or_default();
        assert!(
            instructions.contains("Live mode") && instructions.contains(&format!(":{port}")),
            "{instructions}"
        );
    }

    #[test]
    fn the_figure_requests_reach_the_window_with_absolute_paths() {
        let (port, seen) = window();
        let mut remote: Box<dyn Executor> = Box::new(Remote::new(port));
        let second: FigureRef = "second".into();
        // The stand-in answers these with an error; what matters is what it was sent.
        remote.list_figures(None).unwrap_err();
        remote
            .add_figure(None, Path::new("b.png"), Some("Fig. 2"))
            .unwrap_err();
        remote
            .apply(None, Some(&second), Operation::ClearCrop)
            .unwrap();
        remote
            .export_csv(None, Some(&1.into()), CsvLayout::Wpd)
            .unwrap_err();
        remote
            .export_all(None, Path::new("out"), CsvLayout::Long)
            .unwrap_err();

        let seen = seen.lock().unwrap();
        assert_eq!(seen[1], Request::ListFigures { project: None });
        match &seen[2] {
            Request::AddFigure {
                image,
                name,
                project: None,
            } => {
                assert!(image.is_absolute() && image.ends_with("b.png"));
                assert_eq!(name.as_deref(), Some("Fig. 2"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            seen[3],
            Request::Apply {
                op: Operation::ClearCrop,
                project: None,
                figure: Some(second)
            }
        );
        assert_eq!(
            seen[4],
            Request::ExportCsv {
                layout: CsvLayout::Wpd,
                project: None,
                figure: Some(1.into())
            }
        );
        match &seen[5] {
            Request::ExportAll {
                folder,
                layout: CsvLayout::Long,
                project: None,
            } => assert!(folder.is_absolute() && folder.ends_with("out")),
            other => panic!("{other:?}"),
        }
    }
}
