use flate2::{write::GzEncoder, Compression};
use serde::Serialize;
use std::{fs, io::Write, path::Path};
use tempfile::tempdir;
use worldshelf_core::{merge, scan, Passport, Side};
use zip::{write::SimpleFileOptions, ZipWriter};

fn jar(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}
#[derive(Serialize)]
struct Level {
    #[serde(rename = "Data")]
    data: Data,
}
#[derive(Serialize)]
struct Data {
    #[serde(rename = "Version")]
    version: Version,
    #[serde(rename = "LastPlayed")]
    last: i64,
    // Real level.dat files contain byte arrays; they must not break parsing.
    #[serde(rename = "Flags")]
    flags: fastnbt::ByteArray,
}
#[derive(Serialize)]
struct Version {
    #[serde(rename = "Name")]
    name: String,
}
fn level(root: &Path, version: &str) {
    fs::create_dir_all(root.join("world")).unwrap();
    let mut gz = GzEncoder::new(
        fs::File::create(root.join("world/level.dat")).unwrap(),
        Compression::default(),
    );
    fastnbt::to_writer(
        &mut gz,
        &Level {
            data: Data {
                version: Version {
                    name: version.into(),
                },
                last: 1609459200000,
                flags: fastnbt::ByteArray::new(vec![1, 2, 3]),
            },
        },
    )
    .unwrap();
    gz.finish().unwrap();
}
#[test]
fn vanilla_and_years() {
    let t = tempdir().unwrap();
    level(t.path(), "1.20.4");
    jar(&t.path().join("server.jar"), &[]);
    fs::create_dir(t.path().join("logs")).unwrap();
    fs::write(t.path().join("logs/2022-01-02-1.log.gz"), "").unwrap();
    let p = scan(t.path()).unwrap().passport;
    assert_eq!(p.minecraft.as_deref(), Some("1.20.4"));
    assert_eq!(p.java, Some(17));
    assert_eq!(p.loader.unwrap().kind, "vanilla");
    let y = p.years.unwrap();
    assert_eq!((y.from, y.to), (2021, 2022));
}
#[test]
fn fabric_mods_and_broken() {
    let t = tempdir().unwrap();
    fs::create_dir(t.path().join("mods")).unwrap();
    jar(&t.path().join("fabric-server-launch.jar"), &[]);
    fs::create_dir_all(t.path().join("libraries/net/fabricmc/fabric-loader/0.15.7")).unwrap();
    jar(
        &t.path().join("mods/a.jar"),
        &[(
            "fabric.mod.json",
            r#"{"id":"a","name":"A","version":"1","environment":"client"}"#,
        )],
    );
    jar(
        &t.path().join("mods/b.jar"),
        &[("fabric.mod.json", r#"{"id":"b","version":"2"}"#)],
    );
    fs::write(t.path().join("mods/broken.jar"), "bad").unwrap();
    let report = scan(t.path()).unwrap();
    assert_eq!(
        report.passport.loader.unwrap().version.as_deref(),
        Some("0.15.7")
    );
    assert_eq!(report.passport.mods.len(), 3);
    assert_eq!(report.passport.mods[0].side, Some(Side::Client));
    assert_eq!(report.passport.mods[2].sha512.len(), 128);
    assert_eq!(report.warnings.len(), 1);
}
#[test]
fn forge_metadata() {
    let t = tempdir().unwrap();
    fs::create_dir(t.path().join("mods")).unwrap();
    fs::create_dir_all(
        t.path()
            .join("libraries/net/minecraftforge/forge/1.20.1-47.2.0"),
    )
    .unwrap();
    jar(
        &t.path().join("mods/a.jar"),
        &[(
            "META-INF/mods.toml",
            "[[mods]]\nmodId = 'example'\ndisplayName = 'Example'\nversion = '2'\n",
        )],
    );
    jar(
        &t.path().join("mods/b.jar"),
        &[
            (
                "META-INF/mods.toml",
                "[[mods]]\nmodId = 'placeholder'\nversion = '${file.jarVersion}'\n",
            ),
            (
                "META-INF/MANIFEST.MF",
                "Manifest-Version: 1.0\r\nImplementation-Version: 3.4.5\r\n",
            ),
        ],
    );
    let p = scan(t.path()).unwrap().passport;
    assert_eq!(p.loader.unwrap().version.as_deref(), Some("47.2.0"));
    assert_eq!(p.mods[0].id.as_deref(), Some("example"));
    assert_eq!(p.mods[1].version.as_deref(), Some("3.4.5"));
}
#[test]
fn fallbacks_and_java() {
    for (version, java) in [
        ("1.16.5", 8),
        ("1.17", 16),
        ("1.18", 17),
        ("1.20.4", 17),
        ("1.20.5", 21),
        ("1.21", 21),
    ] {
        let t = tempdir().unwrap();
        jar(&t.path().join(format!("server-{version}.jar")), &[]);
        let p = scan(t.path()).unwrap().passport;
        assert_eq!(p.minecraft.as_deref(), Some(version));
        assert_eq!(p.java, Some(java));
    }
    let t = tempdir().unwrap();
    jar(
        &t.path().join("server.jar"),
        &[("version.json", r#"{"name":"1.19.2"}"#)],
    );
    assert_eq!(
        scan(t.path()).unwrap().passport.minecraft.as_deref(),
        Some("1.19.2")
    );
    let t = tempdir().unwrap();
    jar(
        &t.path().join("server.jar"),
        &[("version.json", r#"{"name":"26.1"}"#)],
    );
    assert_eq!(scan(t.path()).unwrap().passport.java, Some(25));
}
#[test]
fn players_deduplicate() {
    let t = tempdir().unwrap();
    fs::create_dir_all(t.path().join("world/playerdata")).unwrap();
    fs::write(
        t.path().join("usercache.json"),
        r#"[{"uuid":"ABC","name":"Steve"}]"#,
    )
    .unwrap();
    fs::write(
        t.path().join("ops.json"),
        r#"[{"uuid":"abc","name":"Steve"}]"#,
    )
    .unwrap();
    fs::write(t.path().join("world/playerdata/ABC.dat"), "").unwrap();
    fs::write(t.path().join("world/playerdata/def.dat"), "").unwrap();
    let p = scan(t.path()).unwrap().passport;
    assert_eq!(p.players.len(), 2);
    assert_eq!(p.players[0].name.as_deref(), Some("Steve"));
}
#[test]
fn merge_edits() {
    let existing = Passport {
        name: "old".into(),
        java: Some(8),
        edited: vec!["java".into()],
        ..Default::default()
    };
    let scanned = Passport {
        name: "new".into(),
        java: Some(21),
        minecraft: Some("1.21".into()),
        ..Default::default()
    };
    let p = merge(&existing, &scanned);
    assert_eq!(p.name, "old");
    assert_eq!(p.java, Some(8));
    assert_eq!(p.minecraft.as_deref(), Some("1.21"));
}
fn snapshot(root: &Path, dir: &Path, result: &mut Vec<(String, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            snapshot(root, &path, result);
        } else {
            result.push((
                path.strip_prefix(root).unwrap().to_string_lossy().into(),
                fs::read(path).unwrap(),
            ));
        }
    }
    result.sort();
}
#[test]
fn read_only() {
    let t = tempdir().unwrap();
    level(t.path(), "1.20.1");
    jar(&t.path().join("server.jar"), &[]);
    let mut before = vec![];
    snapshot(t.path(), t.path(), &mut before);
    scan(t.path()).unwrap();
    let mut after = vec![];
    snapshot(t.path(), t.path(), &mut after);
    assert_eq!(before, after);
}
#[cfg(unix)]
#[test]
fn ignores_external_symlinks() {
    use std::os::unix::fs::symlink;
    let t = tempdir().unwrap();
    let outside = tempdir().unwrap();
    fs::write(
        outside.path().join("usercache.json"),
        r#"[{"uuid":"outside"}]"#,
    )
    .unwrap();
    symlink(
        outside.path().join("usercache.json"),
        t.path().join("usercache.json"),
    )
    .unwrap();
    assert!(scan(t.path()).unwrap().passport.players.is_empty());
}

#[test]
fn paper_server_26() {
    let t = tempdir().unwrap();
    jar(
        &t.path().join("server.jar"),
        &[
            (
                "META-INF/MANIFEST.MF",
                "Main-Class: io.papermc.paperclip.Main\r\n",
            ),
            (
                "version.json",
                r#"{"id":"26.4.1","name":"26.4.1","java_version":25}"#,
            ),
        ],
    );
    fs::create_dir_all(t.path().join("plugins/Chunky")).unwrap();
    jar(
        &t.path().join("plugins/Chunky-1.5.jar"),
        &[(
            "plugin.yml",
            "name: Chunky\nversion: '1.5.123'\ncommands:\n  name: nested\n",
        )],
    );
    jar(&t.path().join("plugins/odd.jar"), &[]);
    fs::create_dir_all(t.path().join("world/players/data")).unwrap();
    fs::write(
        t.path()
            .join("world/players/data/12deb714-b4ca-38e5-ac8f-b2a6c44057af.dat"),
        "",
    )
    .unwrap();
    let r = scan(t.path()).unwrap();
    let p = r.passport;
    assert_eq!(p.loader.unwrap().kind, "paper");
    assert_eq!(p.minecraft.as_deref(), Some("26.4.1"));
    assert_eq!(p.java, Some(25));
    assert_eq!(p.plugins.len(), 2);
    let chunky = &p.plugins[0];
    assert_eq!(chunky.file, "plugins/Chunky-1.5.jar");
    assert_eq!(chunky.name.as_deref(), Some("Chunky"));
    assert_eq!(chunky.version.as_deref(), Some("1.5.123"));
    assert_eq!(chunky.side, Some(Side::Server));
    assert!(p.mods.is_empty());
    assert_eq!(p.players.len(), 1);
    assert!(r.warnings.iter().any(|w| w.contains("plugins/odd.jar")));
}
