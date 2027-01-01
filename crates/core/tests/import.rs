use filetime::{set_file_mtime, FileTime};
use rusqlite::Connection;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::Path,
};
use tempfile::tempdir;
use worldshelf_core::{
    import::{import, ImportOptions},
    index::{rebuild_index, upsert},
    Passport,
};
use zip::{write::SimpleFileOptions, DateTime, ZipWriter};

fn fixture(root: &Path) {
    for dir in ["mods", "plugins", "logs", "cache", "crash-reports", "empty"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(root.join("server.properties"), "level-name=world").unwrap();
    fs::write(root.join("logs/latest.log"), "log").unwrap();
    fs::write(root.join("cache/data"), [0, 1, 255]).unwrap();
    fs::write(root.join("crash-reports/crash.txt"), "crash").unwrap();
    zip(
        &root.join("mods/example.jar"),
        &[(
            "fabric.mod.json",
            r#"{"id":"example","name":"Example","version":"1","environment":"*"}"#,
        )],
    );
    zip(
        &root.join("plugins/example.jar"),
        &[("plugin.yml", "name: Example\nversion: 2\n")],
    );
}

fn zip(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        let options = SimpleFileOptions::default()
            .last_modified_time(DateTime::from_date_and_time(2019, 3, 10, 12, 0, 0).unwrap());
        zip.start_file(*name, options).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn snapshot(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, dir: &Path, entries: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                entries.insert(relative, None);
                walk(root, &path, entries);
            } else {
                entries.insert(relative, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut entries = BTreeMap::new();
    walk(dir, dir, &mut entries);
    entries
}

#[derive(Deserialize)]
struct FileRecord {
    path: String,
    size: u64,
    sha256: String,
}

#[test]
fn imports_folder_preserving_source_and_hashing_copy() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("My World");
    let archive = temp.path().join("archive");
    fixture(&source);
    let time = FileTime::from_unix_time(1_577_836_800, 0);
    set_file_mtime(source.join("logs/latest.log"), time).unwrap();
    set_file_mtime(&source, time).unwrap();
    let before = snapshot(&source);

    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(report.slug, "My World");
    assert_eq!(report.passport.name, "My World");
    let id = uuid::Uuid::parse_str(report.passport.id.as_deref().unwrap()).unwrap();
    assert_eq!(id.get_version_num(), 4);
    assert_eq!(report.passport.mods[0].file, "server/mods/example.jar");
    assert_eq!(
        report.passport.plugins[0].file,
        "server/plugins/example.jar"
    );
    let years = report.passport.years.as_ref().unwrap();
    assert_eq!((years.from, years.to), (2020, 2020));

    let imported = archive.join("servers").join(&report.slug);
    let stored: Passport =
        serde_json::from_slice(&fs::read(imported.join("server.json")).unwrap()).unwrap();
    assert_eq!(stored, report.passport);
    assert_eq!(snapshot(&source), before);
    assert_eq!(snapshot(&imported.join("server")), before);
    let mtime = |path| FileTime::from_last_modification_time(&fs::metadata(path).unwrap());
    assert_eq!(mtime(source.join("logs/latest.log")), time);
    assert_eq!(mtime(imported.join("server/logs/latest.log")), time);

    let files: Vec<FileRecord> =
        serde_json::from_slice(&fs::read(imported.join("files.json")).unwrap()).unwrap();
    assert!(files.windows(2).all(|pair| pair[0].path < pair[1].path));
    assert_eq!(
        files.len(),
        before.values().filter(|bytes| bytes.is_some()).count()
    );
    for file in files {
        assert!(file.path.starts_with("server/"));
        let bytes = fs::read(imported.join(&file.path)).unwrap();
        assert_eq!(file.size, bytes.len() as u64);
        assert_eq!(file.sha256, hex::encode(Sha256::digest(&bytes)));
    }
}

#[test]
fn imports_zip_with_or_without_wrapper() {
    for prefix in ["wrapped/", ""] {
        let temp = tempdir().unwrap();
        let source = temp.path().join("World.ZIP");
        let archive = temp.path().join("archive");
        zip(
            &source,
            &[
                (&format!("{prefix}server.properties"), "level-name=world"),
                (&format!("{prefix}logs/latest.log"), "hello"),
                ("__MACOSX/._server.properties", "junk"),
            ],
        );
        let before = fs::read(&source).unwrap();
        let report = import(&source, &archive, &ImportOptions::default()).unwrap();
        assert_eq!(report.slug, "World");
        assert_eq!(report.passport.name, "World");
        assert_eq!(report.passport.years.unwrap().from, 2019);
        let copied = archive.join("servers/World/server");
        assert!(copied.join("server.properties").is_file());
        assert_eq!(fs::read(copied.join("logs/latest.log")).unwrap(), b"hello");
        assert!(!copied.join("__MACOSX").exists());
        assert_eq!(fs::read(source).unwrap(), before);
        assert!(empty(&archive.join(".tmp")));
    }
}

fn empty(dir: &Path) -> bool {
    !dir.exists() || fs::read_dir(dir).unwrap().next().is_none()
}

#[test]
fn rejects_zip_escape_paths_and_cleans_up() {
    for bad_path in [
        "../evil",
        "/absolute/evil",
        "folder/../evil",
        "C:/evil",
        "folder\\..\\evil",
        "folder/C:evil",
    ] {
        let temp = tempdir().unwrap();
        let source = temp.path().join("world.zip");
        let archive = temp.path().join("archive");
        zip(&source, &[("server.properties", ""), (bad_path, "evil")]);
        let error = import(&source, &archive, &ImportOptions::default()).unwrap_err();
        assert!(error.to_string().contains("Unsafe ZIP path"), "{error:#}");
        assert!(empty(&archive.join("servers")));
        assert!(empty(&archive.join(".tmp")));
    }
}

#[test]
fn skips_zip_symlinks() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world.zip");
    let archive = temp.path().join("archive");
    let mut zip = ZipWriter::new(File::create(&source).unwrap());
    zip.start_file("server.properties", SimpleFileOptions::default())
        .unwrap();
    zip.add_symlink("shortcut", "../external", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|w| w.contains("ZIP symlink: shortcut")));
    assert!(!archive.join("servers/world/server/shortcut").exists());
    assert!(empty(&archive.join(".tmp")));
}

#[test]
fn sanitizes_slugs_and_numbers_case_insensitive_duplicates() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    let run = |name: &str| {
        import(
            &source,
            &archive,
            &ImportOptions {
                name: Some(name.into()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    assert_eq!(run("  <Мир>  / Лето*.. ").slug, "Мир Лето");
    assert_eq!(run("мир лето").slug, "мир лето-2");
    assert_eq!(run("Мир Лето").slug, "Мир Лето-3");
    assert_eq!(run("CON").slug, "CON-server");
    assert_eq!(run("lpt1.txt").slug, "lpt1-server.txt");
    assert_eq!(run(" \u{0}***..").slug, "server");
    assert_eq!(run("..hidden").slug, "hidden");
    let long = "я".repeat(90);
    assert_eq!(run(&long).slug.chars().count(), 64);
    assert_eq!(run(&long).slug, format!("{}-2", "я".repeat(62)));
}

#[test]
fn finds_shallowest_root_and_limits_search_depth() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("source");
    let archive = temp.path().join("archive");
    let deeper = source.join("a/deeper");
    fs::create_dir_all(&deeper).unwrap();
    fs::write(deeper.join("server.properties"), "").unwrap();
    fs::create_dir_all(source.join("b/world")).unwrap();
    fs::write(source.join("b/world/level.dat"), "marker").unwrap();
    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    let copied = archive.join("servers").join(report.slug).join("server");
    assert!(copied.join("world/level.dat").is_file());
    assert!(!copied.join("server.properties").exists());

    let too_deep = temp.path().join("too-deep");
    fs::create_dir_all(too_deep.join("a/b/c/d")).unwrap();
    fs::write(too_deep.join("a/b/c/d/server.properties"), "").unwrap();
    let error = import(&too_deep, &archive, &ImportOptions::default()).unwrap_err();
    assert!(error.to_string().contains("Cannot find a server root"));
}

#[test]
fn rejects_archive_inside_source_without_writing_it() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    fixture(&source);
    let archive = source.join("archive");
    assert!(import(&source, &archive, &ImportOptions::default()).is_err());
    assert!(!archive.exists());
}

#[cfg(unix)]
#[test]
fn skips_folder_symlinks() {
    use std::os::unix::fs::symlink;
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    symlink(source.join("mods"), source.join("mod-link")).unwrap();
    symlink(temp.path().join("missing"), source.join("dangling")).unwrap();
    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    for name in ["mod-link", "dangling"] {
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains(&format!("Skipped symlink: server/{name}"))));
        assert!(fs::symlink_metadata(archive.join("servers/world/server").join(name)).is_err());
    }
}

#[cfg(unix)]
#[test]
fn failed_copy_removes_partial_directory() {
    use std::os::unix::net::UnixListener;
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    let _socket = UnixListener::bind(source.join("socket")).unwrap();
    let error = import(&source, &archive, &ImportOptions::default()).unwrap_err();
    assert!(error.to_string().contains("Cannot copy special file"));
    assert!(archive.join("servers").is_dir());
    assert!(empty(&archive.join("servers")));
    assert!(!archive.join("index.sqlite").exists());
}

#[test]
fn rebuilds_index_from_passports_and_warns_about_broken_json() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    let index = archive.join("index.sqlite");
    assert!(index.is_file());
    {
        let mut passport = report.passport.clone();
        passport.plugins.clear();
        upsert(&archive, &report.slug, &passport).unwrap();
        let db = Connection::open(&index).unwrap();
        let count = db
            .query_row("SELECT COUNT(*) FROM mods", [], |row| row.get::<_, i64>(0))
            .unwrap();
        assert_eq!(count, 1);
    }
    fs::remove_file(&index).unwrap();
    for slug in ["broken", ".ignored.partial", "older"] {
        fs::create_dir(archive.join("servers").join(slug)).unwrap();
    }
    fs::write(archive.join("servers/broken/server.json"), "{").unwrap();
    fs::write(
        archive.join("servers/older/server.json"),
        r#"{"name":"Older"}"#,
    )
    .unwrap();
    let warnings = rebuild_index(&archive).unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("broken"));
    let db = Connection::open(index).unwrap();
    let count = db
        .query_row("SELECT COUNT(*) FROM servers", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap();
    assert_eq!(count, 2);
    let counts = db
        .query_row(
            "SELECT id, mods_count, plugins_count FROM servers WHERE slug = 'world'",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(counts, (report.passport.id.unwrap(), 1, 1));
    let mut stmt = db
        .prepare("SELECT kind, file, side FROM mods ORDER BY kind")
        .unwrap();
    let items = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(
        items,
        [
            (
                "mod".into(),
                "server/mods/example.jar".into(),
                "both".into()
            ),
            (
                "plugin".into(),
                "server/plugins/example.jar".into(),
                "server".into()
            ),
        ]
    );
}

#[test]
fn keeps_archive_when_index_is_unavailable() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    fs::create_dir_all(archive.join("index.sqlite")).unwrap();
    let report = import(&source, &archive, &ImportOptions::default()).unwrap();
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("Cannot update index.sqlite")));
    assert!(archive.join("servers/world/server.json").is_file());
    assert!(!archive.join("servers/.world.partial").exists());
}

#[test]
fn curseforge_without_key_preserves_offline_import() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("world");
    let archive = temp.path().join("archive");
    fixture(&source);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_worldshelf"))
        .env_remove("CURSEFORGE_API_KEY")
        .args(["import", "--curseforge"])
        .arg(&source)
        .arg(&archive)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("CURSEFORGE_API_KEY"));
    assert!(archive.join("servers/world/server.json").is_file());
}
