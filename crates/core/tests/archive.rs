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
