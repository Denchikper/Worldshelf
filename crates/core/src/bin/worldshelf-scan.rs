//! Prints the passport collected from a server folder as JSON; warnings go to stderr.
use std::{env, path::PathBuf, process::ExitCode};
use worldshelf_core::modrinth::{identify, HttpModrinth};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let first = args.next();
    let modrinth = first.as_deref().is_some_and(|arg| arg == "--modrinth");
    let dir = if modrinth { args.next() } else { first };
    let Some(dir) = dir.map(PathBuf::from) else {
        eprintln!("usage: worldshelf-scan [--modrinth] <server-folder>");
        return ExitCode::from(2);
    };
    match worldshelf_core::scan(&dir) {
        Ok(mut report) => {
            if modrinth {
                report
                    .warnings
                    .extend(identify(&mut report.passport, &HttpModrinth::default()));
            }
            for w in &report.warnings {
                eprintln!("warning: {w}");
            }
            match serde_json::to_string_pretty(&report.passport) {
                Ok(json) => println!("{json}"),
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
