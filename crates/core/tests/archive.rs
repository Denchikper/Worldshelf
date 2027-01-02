use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::tempdir;
use worldshelf_core::archive::{get_server, list_servers, save_server, set_favorite, Edit};

fn fixture(root: &Path, slug: &str, passport: Value) -> PathBuf {
    let dir = root.join("servers").join(slug);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("server.json"),
        serde_json::to_vec(&passport).unwrap(),
    )
    .unwrap();
    dir
}

#[test]
fn lists_old_passports_without_an_index_and_reports_corrupt_entries() {
    let root = tempdir().unwrap();
    let dir = fixture(root.path(), "valid", json!({"name": "Old server"}));
    fs::write(
        dir.join("files.json"),
        r#"[{"path":"server/world.dat","size":12,"sha256":"old"}]"#,
    )
    .unwrap();
    let broken = fixture(root.path(), "broken", json!({}));
    fs::write(broken.join("server.json"), "{").unwrap();

    let list = list_servers(root.path()).unwrap();
    assert_eq!(list.servers.len(), 1);
    assert_eq!(list.warnings.len(), 1);
    let detail = get_server(root.path(), "valid").unwrap();
    assert_eq!(detail.entry.bytes, 12);
    assert_eq!(detail.files[0].path, "server/world.dat");
    assert!(detail.entry.passport.mods.is_empty());
    assert!(detail.notes.is_empty());
    assert!(!detail.entry.favorite);
    assert!(!root.path().join("index.sqlite").exists());
    for slug in ["../other", "valid/", "valid\\other", "C:other", ".", ".."] {
        assert!(get_server(root.path(), slug).is_err(), "{slug}");
    }
}

#[test]
fn saves_only_edited_fields_and_updates_the_index() {
    let root = tempdir().unwrap();
    let before = json!({
        "name": "Old name", "id": "test-id",
        "mods": [{"file":"server/mods/test.jar","sha1":"old","sha512":"old","extension":true}],
        "loader": {"kind":"fabric","extension":"keep"},
        "extension": {"field":"value"}
    });
    let dir = fixture(root.path(), "original", before.clone());
    let mut edit = Edit {
        name: "New name".into(),
        loader: Some(worldshelf_core::Loader {
            kind: "fabric".into(),
            version: None,
        }),
        ..Edit::default()
    };
    save_server(root.path(), "original", edit.clone()).unwrap();
    let after: Value = serde_json::from_slice(&fs::read(dir.join("server.json")).unwrap()).unwrap();
    for field in ["id", "mods", "loader", "extension"] {
        assert_eq!(after[field], before[field]);
    }
    assert_eq!(after["edited"], json!(["name"]));

    edit.notes = "История сервера".into();
    save_server(root.path(), "original", edit.clone()).unwrap();
    set_favorite(root.path(), "original", true).unwrap();
    let detail = get_server(root.path(), "original").unwrap();
    assert_eq!(detail.entry.slug, "original");
    assert_eq!(detail.notes, edit.notes);
    assert!(detail.entry.favorite);
    assert_eq!(detail.entry.passport.edited, ["name", "notes"]);
    let db = rusqlite::Connection::open(root.path().join("index.sqlite")).unwrap();
    let indexed: String = db
        .query_row(
            "SELECT name FROM servers WHERE slug = 'original'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(indexed, "New name");
    edit.name = "  ".into();
    assert!(save_server(root.path(), "original", edit).is_err());
    assert_eq!(
        get_server(root.path(), "original")
            .unwrap()
            .entry
            .passport
            .name,
        "New name"
    );
}

#[test]
fn reports_when_only_the_index_update_fails() {
    let root = tempdir().unwrap();
    fixture(root.path(), "original", json!({"name": "Original"}));
    fs::create_dir(root.path().join("index.sqlite")).unwrap();
    let error = save_server(
        root.path(),
        "original",
        Edit {
            name: "Updated".into(),
            ..Edit::default()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("Паспорт сохранён"));
    assert_eq!(
        get_server(root.path(), "original")
            .unwrap()
            .entry
            .passport
            .name,
        "Updated"
    );
}

#[test]
fn copies_selected_png_under_unique_names() {
    use worldshelf_core::archive::{add_screenshot, read_screenshot};

    let root = tempdir().unwrap();
    let dir = fixture(root.path(), "valid", json!({"name": "Valid"}));
    let source = tempdir().unwrap();
    let png = source.path().join("chosen.PNG");
    fs::write(&png, include_bytes!("../../../assets/worldshelf-icon.png")).unwrap();
    let first = add_screenshot(root.path(), "valid", &png).unwrap();
    let second = add_screenshot(root.path(), "valid", &png).unwrap();
    assert_ne!(first, second);
    let png_data = fs::read(&png).unwrap();
    assert_eq!(
        fs::read(dir.join("screenshots").join(&first)).unwrap(),
        png_data
    );
    let url = read_screenshot(root.path(), "valid", &first).unwrap();
    assert!(url.starts_with("data:image/png;base64,"));
    assert_eq!(
        get_server(root.path(), "valid").unwrap().screenshots.len(),
        2
    );
    assert!(read_screenshot(root.path(), "valid", "../server.json").is_err());

    let fake = source.path().join("fake.png");
    fs::write(&fake, &png_data[..8]).unwrap();
    assert!(add_screenshot(root.path(), "valid", &fake).is_err());
    let wrong = source.path().join("wrong.jpg");
    fs::write(&wrong, png_data).unwrap();
    assert!(add_screenshot(root.path(), "valid", &wrong).is_err());

    let jpeg = source.path().join("chosen.jpeg");
    image::RgbImage::new(1, 1).save(&jpeg).unwrap();
    let name = add_screenshot(root.path(), "valid", &jpeg).unwrap();
    assert!(read_screenshot(root.path(), "valid", &name)
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
}

#[cfg(unix)]
#[test]
fn rejects_archive_symlinks_for_screenshots_and_passports() {
    use std::os::unix::fs::symlink;
    use worldshelf_core::archive::{add_screenshot, read_screenshot};

    let root = tempdir().unwrap();
    let outside = tempdir().unwrap();
    let dir = fixture(root.path(), "valid", json!({"name": "Valid"}));
    let outside_server = fixture(outside.path(), "outside", json!({"name": "Outside"}));
    let png = outside.path().join("example.png");
    fs::write(&png, include_bytes!("../../../assets/worldshelf-icon.png")).unwrap();

    symlink(&outside_server, root.path().join("servers/linked")).unwrap();
    assert!(get_server(root.path(), "linked").is_err());
    assert!(add_screenshot(root.path(), "linked", &png).is_err());
    assert!(!outside_server.join("screenshots").exists());

    symlink(outside.path(), dir.join("screenshots")).unwrap();
    assert!(add_screenshot(root.path(), "valid", &png).is_err());
    assert!(read_screenshot(root.path(), "valid", "example.png").is_err());
    fs::remove_file(dir.join("screenshots")).unwrap();
    fs::create_dir(dir.join("screenshots")).unwrap();
    symlink(&png, dir.join("screenshots/example.png")).unwrap();
    assert!(read_screenshot(root.path(), "valid", "example.png").is_err());

    fs::remove_file(dir.join("server.json")).unwrap();
    symlink(outside_server.join("server.json"), dir.join("server.json")).unwrap();
    assert!(get_server(root.path(), "valid").is_err());
    assert!(set_favorite(root.path(), "valid", true).is_err());
}

#[test]
fn cover_survives_reload_and_invalid_replacements() {
    use worldshelf_core::archive::{preview_cover, set_cover};
    let root = tempdir().unwrap();
    let dir = fixture(root.path(), "snow", json!({"name":"Snow","favorite":true}));
    let choose = |preset, source| set_cover(root.path(), "snow", preset, source);
    let photo = root.path().join("photo.jpg");
    image::RgbImage::new(1200, 900).save(&photo).unwrap();
    let original = fs::read(&photo).unwrap();
    choose(Some("sunset"), None).unwrap();
    assert_eq!(
        list_servers(root.path()).unwrap().servers[0]
            .cover
            .as_deref(),
        Some("sunset")
    );
    let preview = preview_cover(&photo).unwrap();
    assert!(preview.starts_with("data:image/png;base64,"));
    assert_eq!(
        choose(None, Some(&photo)).unwrap().cover,
        Some(preview.clone())
    );
    assert_eq!(fs::read(&photo).unwrap(), original);
    assert!(dir.join("cover.png").is_file());
    assert!(choose(Some("../x"), None).is_err());
    assert!(choose(Some("snow"), Some(&photo)).is_err());
    fs::write(&photo, b"broken").unwrap();
    assert!(choose(None, Some(&photo)).is_err());
    let saved = get_server(root.path(), "snow").unwrap();
    assert!(saved.entry.favorite);
    assert_eq!(saved.entry.cover, Some(preview));
    assert!(saved.screenshots.is_empty());
    choose(Some("forest"), None).unwrap();
    assert!(!dir.join("cover.png").exists());
    choose(None, None).unwrap();
    assert!(get_server(root.path(), "snow")
        .unwrap()
        .entry
        .cover
        .is_none());
}

#[test]
fn deletes_server_and_its_own_run_without_retaining_a_copy() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("archive");
    let dir = fixture(
        &root,
        "example",
        json!({"name": "Example", "id": "test-id"}),
    );
    let run = temp.path().join("runs/example");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join(".worldshelf-id"), "other-id").unwrap();
    assert!(worldshelf_core::archive::delete_server(&root, "example").is_err());
    assert!(dir.exists() && run.exists());

    fs::write(run.join(".worldshelf-id"), "test-id").unwrap();
    worldshelf_core::archive::delete_server(&root, "example").unwrap();
    assert!(!run.exists());
    assert!(fs::read_dir(dir.parent().unwrap())
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn lists_empty_server_directories() {
    let root = tempdir().unwrap();
    let dir = fixture(root.path(), "valid", json!({"name": "Server"}));
    fs::create_dir_all(dir.join("server/world/empty")).unwrap();
    let detail = get_server(root.path(), "valid").unwrap();
    assert_eq!(detail.directories, ["world", "world/empty"]);
    assert!(detail.files.is_empty());
}

#[test]
fn lists_empty_directories_in_owned_working_copy() {
    let root = tempdir().unwrap();
    let archive = root.path().join("archive");
    let dir = fixture(
        &archive,
        "valid",
        json!({"name": "Server", "id": "test-id"}),
    );
    fs::create_dir(dir.join("server")).unwrap();
    let run = root.path().join("runs/valid");
    fs::create_dir_all(run.join("mods")).unwrap();
    fs::write(run.join("server.jar"), b"jar").unwrap();
    fs::write(run.join(".worldshelf-id"), "foreign").unwrap();
    assert!(!get_server(&archive, "valid").unwrap().working_copy);
    assert!(worldshelf_core::archive::working_copy_path(&archive, "valid").is_err());
    fs::write(run.join(".worldshelf-id"), "test-id").unwrap();
    let detail = get_server(&archive, "valid").unwrap();
    assert!(detail.working_copy);
    assert_eq!(
        worldshelf_core::archive::working_copy_path(&archive, "valid").unwrap(),
        run.canonicalize().unwrap()
    );
    assert_eq!(detail.directories, ["mods"]);
    assert_eq!(detail.files[0].path, "server/server.jar");
    assert_eq!(detail.files.len(), 1);
}
