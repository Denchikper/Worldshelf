use anyhow::Result;
use std::{env, path::PathBuf, process::ExitCode};
use worldshelf_core::{
    import::{import, ImportOptions},
    index::rebuild_index,
    modrinth::{identify, HttpModrinth, ModrinthApi},
    scan,
};

enum Command {
    Scan {
        source: PathBuf,
        modrinth: bool,
    },
    Import {
        source: PathBuf,
        archive: PathBuf,
        name: Option<String>,
        curseforge: bool,
        modrinth: bool,
    },
    Reindex(PathBuf),
}

fn parse() -> Option<Command> {
    let mut args = env::args_os().skip(1);
    let command = args.next()?;
    let command = command.to_str()?;
    let mut flags = true;
    let mut modrinth = false;
    let mut name = None;
    let mut curseforge = false;
    let mut paths = Vec::new();
    while let Some(arg) = args.next() {
        if flags && arg.as_encoded_bytes().starts_with(b"-") {
            match arg.to_str()? {
                "--" => flags = false,
                "--modrinth" if !modrinth && matches!(command, "scan" | "import") => {
                    modrinth = true
                }
                "--curseforge" if !curseforge && command == "import" => curseforge = true,
                "--name" if name.is_none() && command == "import" => {
                    let value = args.next()?.into_string().ok()?;
                    if value.starts_with("--") {
                        return None;
                    }
                    name = Some(value);
                }
                _ => return None,
            }
        } else {
            paths.push(PathBuf::from(arg));
        }
    }

    match (command, paths.len()) {
        ("scan", 1) => Some(Command::Scan {
            source: paths.pop()?,
            modrinth,
        }),
        ("import", 2) => Some(Command::Import {
            archive: paths.pop()?,
            source: paths.pop()?,
            name,
            curseforge,
            modrinth,
        }),
        ("reindex", 1) => Some(Command::Reindex(paths.pop()?)),
        _ => None,
    }
}

fn run(command: Command) -> Result<()> {
    let warnings = match command {
        Command::Scan { source, modrinth } => {
            let mut report = scan(&source)?;
            if modrinth {
                report
                    .warnings
                    .extend(identify(&mut report.passport, &HttpModrinth::default()));
            }
            println!("{}", serde_json::to_string_pretty(&report.passport)?);
            report.warnings
        }
        Command::Import {
            source,
            archive,
            name,
            curseforge,
            modrinth,
        } => {
            let api = modrinth.then(HttpModrinth::default);
            let opts = ImportOptions {
                name,
                curseforge,
                modrinth: api.as_ref().map(|api| api as &dyn ModrinthApi),
            };
            let report = import(&source, &archive, &opts)?;
            println!("{}", report.slug);
            report.warnings
        }
        Command::Reindex(archive) => rebuild_index(&archive)?,
    };
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some(command) = parse() else {
        eprintln!("usage: worldshelf scan [--modrinth] <server-folder>");
        eprintln!("       worldshelf import [--modrinth] [--curseforge] [--name <name>] <source> <archive>");
        eprintln!("       worldshelf reindex <archive>");
        return ExitCode::from(2);
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
