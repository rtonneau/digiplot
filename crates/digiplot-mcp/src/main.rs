//! `digiplot-mcp`: the MCP server of digiplot, speaking the Model Context Protocol on stdio, so
//! an AI agent can digitise a figure (ADR 0005).
//!
//! Headless mode: the tools work on Project folders, with no window; every change is saved to
//! `project.json` at once. Stdout carries the protocol, so diagnostics go to stderr.

mod headless;
mod tools;

use std::path::PathBuf;

use headless::Headless;
use tools::Executor;

const USAGE: &str = "\
digiplot-mcp: MCP server (stdio) for AI-assisted figure digitisation with digiplot

Usage: digiplot-mcp [--project <folder>]

  --project <folder>  open this Project folder (`<name>.digiplot`) at start
  -h, --help          print this help
  -V, --version       print the version

Headless mode: the tools work on Project folders and save every change at once.";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Cli {
    Serve { project: Option<PathBuf> },
    Help,
    Version,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut project = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--project" => {
                let folder = args.next().ok_or("--project needs a Project folder")?;
                project = Some(PathBuf::from(folder));
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(Cli::Serve { project })
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let project = match parse_args(std::env::args().skip(1)) {
        Ok(Cli::Serve { project }) => project,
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
    let mut executor = Headless::new();
    if let Some(folder) = project
        && let Err(e) = executor.open_project(&folder)
    {
        eprintln!("digiplot-mcp: cannot open `{}`: {e}", folder.display());
        std::process::exit(1);
    }
    if let Err(e) = tools::serve_stdio(Box::new(executor)).await {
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

    #[test]
    fn command_line() {
        assert_eq!(parse(&[]), Ok(Cli::Serve { project: None }));
        assert_eq!(
            parse(&["--project", "a.digiplot"]),
            Ok(Cli::Serve {
                project: Some(PathBuf::from("a.digiplot"))
            })
        );
        assert_eq!(parse(&["--help"]), Ok(Cli::Help));
        assert_eq!(parse(&["-V"]), Ok(Cli::Version));
        assert!(parse(&["--project"]).unwrap_err().contains("folder"));
        assert!(
            parse(&["--connect", "7994"])
                .unwrap_err()
                .contains("--connect")
        );
    }
}
