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
use digiplot_core::{CropRegion, DetectedAxes, OpOutcome, Operation};

use crate::tools::{
    ExecResult, Executor, Exported, Mode, ProjectInfo, Saved, Step, View, ViewRequest,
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

    fn state(&mut self) -> ExecResult<ProjectInfo> {
        Remote::state(self)
    }

    fn apply(&mut self, op: Operation) -> ExecResult<OpOutcome> {
        Remote::apply(self, op)
    }

    fn view(&mut self, request: ViewRequest) -> ExecResult<View> {
        Remote::view(self, request)
    }

    fn detect_axes(&mut self, region: Option<CropRegion>) -> ExecResult<DetectedAxes> {
        Remote::detect_axes(self, region)
    }

    fn image_colours(&mut self, region: Option<CropRegion>) -> ExecResult<Vec<[u8; 3]>> {
        Remote::image_colours(self, region)
    }

    fn undo(&mut self) -> ExecResult<Step> {
        Remote::undo(self)
    }

    fn redo(&mut self) -> ExecResult<Step> {
        Remote::redo(self)
    }

    fn save(&mut self) -> ExecResult<Saved> {
        Remote::save(self)
    }

    fn export(&mut self) -> ExecResult<Exported> {
        Remote::export(self)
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
                Request::State | Request::OpenProject { .. } => {
                    Reply::Project(Box::new(ProjectInfo {
                        unsaved: true,
                        ..ProjectInfo::new(Path::new("/w/fig.digiplot"), &history)
                    }))
                }
                Request::Apply { op } => match digiplot_core::apply(&mut history, op) {
                    Ok(outcome) => Reply::Outcome(outcome),
                    Err(e) => Reply::Error(e.to_string()),
                },
                Request::Save => Reply::Error("refused: project.json changed on disk".into()),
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

        let info = remote.state().unwrap();
        assert!(info.unsaved);
        assert_eq!(info.state.name, "fig");
        let outcome = remote
            .apply(Operation::AddDataset {
                name: "OH".into(),
                colour: None,
            })
            .unwrap();
        assert!(outcome.changed && outcome.dataset == Some(0));
        // The window's refusal reaches the agent as it is.
        assert!(remote.save().unwrap_err().contains("changed on disk"));
        // A relative folder is made absolute here: the window's working directory differs.
        remote.open_project(Path::new("rel.digiplot")).unwrap();

        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], Request::Hello, "greets the window first");
        assert!(matches!(seen[1], Request::State));
        assert!(matches!(seen[2], Request::Apply { .. }));
        assert!(matches!(seen[3], Request::Save));
        match &seen[4] {
            Request::OpenProject { folder } => {
                assert!(folder.is_absolute(), "{}", folder.display());
                assert!(folder.ends_with("rel.digiplot"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(seen.len(), 5, "one connection, one request per call");
    }

    #[test]
    fn with_no_window_a_tool_says_how_to_start_one() {
        // A freed ephemeral port can be taken by a test running in parallel before we connect,
        // so try a few fresh ones: with no window on it, the error says how to start one.
        let (port, remote) = (0..5)
            .find_map(|_| {
                let port = bind(0).unwrap().local_addr().unwrap().port();
                let mut remote = Remote::new(port);
                let err = Executor::state(&mut remote).unwrap_err();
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
}
