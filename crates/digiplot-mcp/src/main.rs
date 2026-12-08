//! `digiplot-mcp`: the MCP server of digiplot, speaking the Model Context Protocol on stdio, so
//! an AI agent can digitise a figure (ADR 0005).
//!
//! Headless mode (the default): the tools work on Project folders, with no window; every change
//! is saved to the Project files at once. Live mode (`--connect <port>`): the tools drive the window
//! started with `digiplot --control <port>`. Stdout carries the protocol, so diagnostics go to
//! stderr.

mod headless;
mod remote;
mod tools;

use std::path::PathBuf;

use digiplot_core::control::DEFAULT_PORT;
use headless::Headless;
use remote::Remote;
use tools::Executor;

const USAGE: &str = "\
digiplot-mcp: MCP server (stdio) for AI-assisted figure digitisation with digiplot

Usage: digiplot-mcp [--project <folder> | --connect [<port>]]

  --project <folder>  Headless mode: open this Project folder (`<name>.digiplot`) at start
  --connect [<port>]  Live mode: drive the digiplot window started with
                      `digiplot --control <port>` (default port 7994)
  -h, --help          print this help
  -V, --version       print the version

Headless mode (without --connect): the tools work on Project folders and save every change at
once. Live mode: each change is one undo step in the window, saved by the save tool or the user.";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Cli {
    Serve {
        project: Option<PathBuf>,
        /// Live mode on this Control port.
        connect: Option<u16>,
    },
    Help,
    Version,
}

/// A Control port number: 1 to 65535.
fn port(text: &str) -> Option<u16> {
    text.parse().ok().filter(|p| *p != 0)
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut project = None;
    let mut connect = None;
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--project" => {
                let folder = args.next().ok_or("--project needs a Project folder")?;
                project = Some(PathBuf::from(folder));
            }
            // The port is optional: the next argument is taken only if it is a number.
            "--connect" => {
                connect = Some(match args.peek().map(|a| a.parse::<u64>()) {
                    Some(Ok(_)) => {
                        let text = args.next().unwrap_or_default();
                        port(&text).ok_or(format!(
                            "--connect needs a port from 1 to 65535, not {text}"
                        ))?
                    }
                    _ => DEFAULT_PORT,
                });
            }
            other => match other.strip_prefix("--connect=") {
                Some(text) => {
                    connect = Some(port(text).ok_or(format!(
                        "--connect needs a port from 1 to 65535, not {text}"
                    ))?);
                }
                None => return Err(format!("unknown argument `{other}`")),
            },
        }
    }
    if project.is_some() && connect.is_some() {
        return Err(
            "--project is for Headless mode; in Live mode the window holds the Project: \
                    start it with `digiplot --control <port> <folder>`, or call open_project"
                .into(),
        );
    }
    Ok(Cli::Serve { project, connect })
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (project, connect) = match parse_args(std::env::args().skip(1)) {
        Ok(Cli::Serve { project, connect }) => (project, connect),
        Ok(Cli::Help) => {
            println!("{USAGE}");
            return;
        }
        Ok(Cli::Version) => {
            println!("digiplot-mcp {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Err(e) => {
            eprintln!("digiplot-mcp: {e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let executor: Box<dyn Executor> = match connect {
        // Connects on the first tool call, so the window may start after this server.
        Some(port) => Box::new(Remote::new(port)),
        None => {
            let mut headless = Headless::new();
            if let Some(folder) = project
                && let Err(e) = headless.open_project(&folder)
            {
                eprintln!("digiplot-mcp: cannot open `{}`: {e}", folder.display());
                std::process::exit(1);
            }
            Box::new(headless)
        }
    };
    if let Err(e) = tools::serve_stdio(executor).await {
        eprintln!("digiplot-mcp: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    fn serve(project: Option<&str>, connect: Option<u16>) -> Result<Cli, String> {
        Ok(Cli::Serve {
            project: project.map(PathBuf::from),
            connect,
        })
    }

    #[test]
    fn command_line() {
        assert_eq!(parse(&[]), serve(None, None));
        assert_eq!(
            parse(&["--project", "a.digiplot"]),
            serve(Some("a.digiplot"), None)
        );
        assert_eq!(parse(&["--help"]), Ok(Cli::Help));
        assert_eq!(parse(&["-V"]), Ok(Cli::Version));
        assert!(parse(&["--project"]).unwrap_err().contains("folder"));
        assert!(
            parse(&["--frobnicate"])
                .unwrap_err()
                .contains("--frobnicate")
        );
    }

    #[test]
    fn connect_takes_an_optional_port() {
        assert_eq!(parse(&["--connect", "7995"]), serve(None, Some(7995)));
        assert_eq!(parse(&["--connect=8000"]), serve(None, Some(8000)));
        assert_eq!(parse(&["--connect"]), serve(None, Some(DEFAULT_PORT)));
        assert_eq!(parse(&["--connect", "--help"]), Ok(Cli::Help));
        for bad in [
            &["--connect", "0"][..],
            &["--connect", "70000"],
            &["--connect=x"],
        ] {
            let err = parse(bad).unwrap_err();
            assert!(err.contains("1 to 65535"), "{bad:?}: {err}");
        }
        let err = parse(&["--connect", "--project", "a.digiplot"]).unwrap_err();
        assert!(err.contains("digiplot --control"), "{err}");
    }
}
