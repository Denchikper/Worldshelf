use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Utc};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use sha2::Sha512;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub mod archive;
pub mod curseforge;
pub mod import;
pub mod index;
pub mod launch;
pub mod modrinth;
pub mod plugin_catalog;

fn schema() -> u8 {
    1
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Passport {
    #[serde(default = "schema")]
    pub schema: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minecraft: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader: Option<Loader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub years: Option<Years>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<Player>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<Mod>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<Mod>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<String>,
}
impl Default for Passport {
    fn default() -> Self {
        Self {
            schema: 1,
            id: None,
            name: String::new(),
            minecraft: None,
            loader: None,
            java: None,
            years: None,
            players: Vec::new(),
            ending: None,
            mods: Vec::new(),
            plugins: Vec::new(),
            edited: Vec::new(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Loader {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Years {
    pub from: i32,
    pub to: i32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Player {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub uuid: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Client,
    Server,
    Both,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Modrinth {
    pub project: String,
    pub version: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CurseForge {
    pub project: u32,
    pub file: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mod {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub sha1: String,
    pub sha512: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modrinth: Option<Modrinth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curseforge: Option<CurseForge>,
}
#[derive(Debug)]
pub struct ScanReport {
    pub passport: Passport,
    pub warnings: Vec<String>,
}

// Resolve every accessed path, including intermediate components, against the root.
fn safe(root: &Path, path: &Path) -> Option<PathBuf> {
    let p = path.canonicalize().ok()?;
    p.starts_with(root).then_some(p)
}
fn entries(root: &Path, dir: &Path) -> Vec<PathBuf> {
    let Some(dir) = safe(root, dir) else {
        return vec![];
    };
    let Ok(items) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut paths: Vec<_> = items
        .flatten()
        .map(|e| e.path())
        .filter(|p| safe(root, p).is_some())
        .collect();
    paths.sort();
    paths
}
fn read(root: &Path, path: &Path) -> Option<Vec<u8>> {
    fs::read(safe(root, path)?).ok()
}
fn text(root: &Path, path: &Path) -> Option<String> {
    String::from_utf8(read(root, path)?).ok()
}
fn version_in(s: &str) -> Option<String> {
    for (i, c) in s.char_indices() {
        if c != '1' || !s[i..].starts_with("1.") || (i > 0 && s.as_bytes()[i - 1].is_ascii_digit())
        {
            continue;
        }
        let v: String = s[i..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let v = v.trim_end_matches('.');
        if v.split('.').count() >= 2
            && v.split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(v.to_owned());
        }
    }
    None
}
fn java_version(v: &str) -> Option<u8> {
    let mut parts = v.split('.').map(str::parse::<u32>);
    match parts.next()?.ok()? {
        1 => {}
        // Year-based versions (26.1 and later) require Java 25.
        26.. => return Some(25),
        _ => return None,
    }
    let minor = parts.next()?.ok()?;
    let patch = parts.next().and_then(Result::ok).unwrap_or(0);
    Some(if minor <= 16 {
        8
    } else if minor == 17 {
        16
    } else if minor < 20 || (minor == 20 && patch <= 4) {
        17
    } else {
        21
    })
}
fn jar_json(path: &Path, name: &str) -> Option<Value> {
    let mut zip = ZipArchive::new(File::open(path).ok()?).ok()?;
    let result = serde_json::from_reader(zip.by_name(name).ok()?).ok();
    result
}
fn jar_text(path: &Path, name: &str) -> Option<String> {
    let mut zip = ZipArchive::new(File::open(path).ok()?).ok()?;
    let mut data = String::new();
    zip.by_name(name).ok()?.read_to_string(&mut data).ok()?;
    Some(data)
}
fn nbt<'a>(value: &'a fastnbt::Value, path: &[&str]) -> Option<&'a fastnbt::Value> {
    path.iter().try_fold(value, |v, key| match v {
        fastnbt::Value::Compound(map) => map.get(*key),
        _ => None,
    })
}
// Top-level `key: value` from plugin.yml / paper-plugin.yml; nested keys are indented and skipped.
fn yaml_field(data: &str, key: &str) -> Option<String> {
    data.lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            (k == key).then(|| v.trim().trim_matches(['"', '\'']).to_owned())
        })
        .filter(|v| !v.is_empty())
}
fn plugin_metadata(path: &Path, m: &mut Mod) -> bool {
    let Some(data) = ["paper-plugin.yml", "plugin.yml"]
        .iter()
        .find_map(|name| jar_text(path, name))
    else {
        return false;
    };
    m.name = yaml_field(&data, "name");
    m.id = m.name.as_ref().map(|n| n.to_lowercase());
    m.version = yaml_field(&data, "version");
    m.name.is_some()
}
fn version_dirs(root: &Path, path: &str) -> Vec<String> {
    entries(root, &root.join(path))
        .into_iter()
        .filter(|p| p.is_dir())
        .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
        .collect()
}
fn loader(root: &Path, jars: &[PathBuf]) -> Option<Loader> {
    let checks = [
        ("fabric", "libraries/net/fabricmc/fabric-loader"),
        ("quilt", "libraries/org/quiltmc/quilt-loader"),
        ("forge", "libraries/net/minecraftforge/forge"),
        ("neoforge", "libraries/net/neoforged/neoforge"),
    ];
    for (kind, dir) in checks {
        let versions = version_dirs(root, dir);
        let present = !versions.is_empty()
            || ((kind == "fabric" || kind == "quilt")
                && (safe(root, &root.join(format!(".{kind}"))).is_some()
                    || jars.iter().any(|p| {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&format!("{kind}-server-launch"))
                    })));
        if present {
            let version = versions
                .last()
                .map(|v| {
                    if kind == "forge" {
                        v.split_once('-').map_or(v.as_str(), |(_, ver)| ver)
                    } else {
                        v
                    }
                })
                .map(str::to_owned);
            return Some(Loader {
                kind: kind.into(),
                version,
            });
        }
    }
    // Paper ships as a paperclip launcher that is often renamed to server.jar.
    if jars.iter().any(|p| {
        jar_text(p, "META-INF/MANIFEST.MF").is_some_and(|m| m.contains("io.papermc.paperclip"))
    }) {
        return Some(Loader {
            kind: "paper".into(),
            version: None,
        });
    }
    for kind in ["paper", "spigot"] {
        if jars.iter().any(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .contains(kind)
        }) {
            return Some(Loader {
                kind: kind.into(),
                version: None,
            });
        }
    }
    (!jars.is_empty()).then(|| Loader {
        kind: "vanilla".into(),
        version: None,
    })
}
fn jar_files(root: &Path, dir: &str) -> Vec<(PathBuf, PathBuf)> {
    entries(root, &root.join(dir))
        .into_iter()
        .filter(|p| p.is_file() && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("jar")))
        .filter_map(|p| safe(root, &p).map(|real| (p, real)))
        .collect()
}
fn hashed(path: &Path, real: &Path, dir: &str) -> Result<Mod> {
    let mut reader = BufReader::new(
        File::open(real).with_context(|| format!("Cannot open {}", path.display()))?,
    );
    let mut sha1 = Sha1::new();
    let mut sha512 = Sha512::new();
    let mut buf = [0; 65536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha1.update(&buf[..n]);
        sha512.update(&buf[..n]);
    }
    Ok(Mod {
        file: format!(
            "{dir}/{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ),
        id: None,
        name: None,
        version: None,
        sha1: hex::encode(sha1.finalize()),
        sha512: hex::encode(sha512.finalize()),
        side: None,
        modrinth: None,
        curseforge: None,
    })
}
fn manifest_version(zip: &mut ZipArchive<File>) -> Option<String> {
    let mut data = String::new();
    zip.by_name("META-INF/MANIFEST.MF")
        .ok()?
        .read_to_string(&mut data)
        .ok()?;
    data.lines()
        .find_map(|l| l.strip_prefix("Implementation-Version:"))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}
fn metadata(path: &Path, m: &mut Mod) -> Result<bool> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    for file in [
        "fabric.mod.json",
        "quilt.mod.json",
        "META-INF/mods.toml",
        "META-INF/neoforge.mods.toml",
        "mcmod.info",
    ] {
        let Ok(mut entry) = zip.by_name(file) else {
            continue;
        };
        let mut data = String::new();
        entry.read_to_string(&mut data)?;
        let value: Value = if file.ends_with(".toml") {
            serde_json::to_value(toml::from_str::<toml::Value>(&data)?)?
        } else {
            serde_json::from_str(&data)?
        };
        let obj = if file == "quilt.mod.json" {
            &value["quilt_loader"]
        } else if file.ends_with(".toml") {
            &value["mods"][0]
        } else if file == "mcmod.info" {
            if value.is_array() {
                &value[0]
            } else {
                &value["modList"][0]
            }
        } else {
            &value
        };
        let get = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| obj.get(*k).and_then(Value::as_str).map(str::to_owned))
        };
        m.id = get(&["id", "modId", "modid"]);
        m.name = get(&["name", "displayName"])
            .or_else(|| obj["metadata"]["name"].as_str().map(str::to_owned));
        m.version = get(&["version"]);
        // Forge mods often ship `version = "${file.jarVersion}"`; the real value is in the manifest.
        if m.version.as_deref().is_some_and(|v| v.contains("${")) {
            drop(entry);
            m.version = manifest_version(&mut zip);
        }
        if file == "fabric.mod.json" {
            m.side = match obj["environment"].as_str() {
                Some("client") => Some(Side::Client),
                Some("server") => Some(Side::Server),
                Some("*") => Some(Side::Both),
                _ => None,
            };
        }
        return Ok(m.id.is_some() || m.name.is_some() || m.version.is_some());
    }
    Ok(false)
}

pub fn scan(dir: &Path) -> Result<ScanReport> {
    let root = dir.canonicalize().context("cannot open server folder")?;
    anyhow::ensure!(root.is_dir(), "server path is not a directory");
    let mut warnings = Vec::new();
    let mut passport = Passport {
        schema: 1,
        name: root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ..Default::default()
    };
    let world_name = text(&root, &root.join("server.properties"))
        .and_then(|s| {
            s.lines()
                .filter_map(|line| line.trim().split_once('='))
                .find(|(k, _)| k.trim() == "level-name")
                .map(|(_, v)| v.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "world".into());
    let world = root.join(world_name);
    let mut years = Vec::new();
    if let Some(data) = read(&root, &world.join("level.dat")) {
        let parsed: Result<fastnbt::Value, _> =
            fastnbt::from_reader(GzDecoder::new(data.as_slice()));
        match parsed {
            Ok(level) => {
                if let Some(fastnbt::Value::String(name)) =
                    nbt(&level, &["Data", "Version", "Name"])
                {
                    passport.minecraft = Some(name.clone());
                }
                if let Some(fastnbt::Value::Long(ms)) = nbt(&level, &["Data", "LastPlayed"]) {
                    if let Some(date) = DateTime::from_timestamp_millis(*ms) {
                        years.push(date.year());
                    }
                }
            }
            Err(e) => warnings.push(format!("Cannot read level.dat: {e}")),
        }
    }
    let jars: Vec<_> = entries(&root, &root)
        .into_iter()
        .filter(|p| p.is_file() && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("jar")))
        .collect();
    let version_json = jars
        .iter()
        .filter_map(|p| safe(&root, p))
        .find_map(|p| jar_json(&p, "version.json"));
    if passport.minecraft.is_none() {
        passport.minecraft = version_json.as_ref().and_then(|v| {
            v["name"]
                .as_str()
                .or_else(|| v["id"].as_str())
                .map(str::to_owned)
        });
    }
    if passport.minecraft.is_none() {
        passport.minecraft = jars
            .iter()
            .find_map(|p| version_in(&p.file_name()?.to_string_lossy()));
    }
    if passport.minecraft.is_none() {
        passport.minecraft = launch::forge_script(&root)
            .and_then(|(_, version)| Some(version.split_once('-')?.0.to_owned()));
    }
    passport.loader = loader(&root, &jars);
    passport.java = version_json
        .as_ref()
        .and_then(|v| v["java_version"].as_u64())
        .and_then(|j| u8::try_from(j).ok())
        .or_else(|| passport.minecraft.as_deref().and_then(java_version));
    for (path, real) in jar_files(&root, "mods") {
        let mut item = hashed(&path, &real, "mods")?;
        match metadata(&real, &mut item) {
            Ok(true) => {}
            Ok(false) => warnings.push(format!("Unknown mod metadata: {}", item.file)),
            Err(e) => warnings.push(format!("Cannot read mod metadata {}: {e}", item.file)),
        }
        passport.mods.push(item);
    }
    for (path, real) in jar_files(&root, "plugins") {
        let mut item = hashed(&path, &real, "plugins")?;
        if !plugin_metadata(&real, &mut item) {
            warnings.push(format!("Unknown plugin metadata: {}", item.file));
        }
        item.side = Some(Side::Server);
        passport.plugins.push(item);
    }
    let mut players: BTreeMap<String, Player> = BTreeMap::new();
    for file in ["usercache.json", "whitelist.json", "ops.json"] {
        if let Some(data) = read(&root, &root.join(file)) {
            match serde_json::from_slice::<Vec<Value>>(&data) {
                Ok(items) => {
                    for item in items {
                        if let Some(uuid) = item["uuid"].as_str().filter(|s| !s.is_empty()) {
                            let name = item["name"].as_str().map(str::to_owned);
                            let p = players.entry(uuid.to_ascii_lowercase()).or_insert_with(|| {
                                Player {
                                    uuid: uuid.to_owned(),
                                    name: None,
                                }
                            });
                            if p.name.is_none() {
                                p.name = name;
                            }
                        }
                    }
                }
                Err(e) => warnings.push(format!("Cannot read {file}: {e}")),
            }
        }
    }
    // Before 26.x player files are in playerdata/, since then in players/data/.
    let player_files = [world.join("playerdata"), world.join("players/data")]
        .iter()
        .flat_map(|dir| entries(&root, dir))
        .collect::<Vec<_>>();
    for path in player_files {
        if path.is_file() && path.extension().is_some_and(|s| s == "dat") {
            if let Some(uuid) = path.file_stem().and_then(|s| s.to_str()) {
                players
                    .entry(uuid.to_ascii_lowercase())
                    .or_insert_with(|| Player {
                        uuid: uuid.to_owned(),
                        name: None,
                    });
            }
        }
    }
    passport.players = players.into_values().collect();
    let mut fallback = Vec::new();
    for path in entries(&root, &root.join("logs")) {
        if !path.is_file() {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name == "latest.log" || name.ends_with(".log.gz") {
            if let Some(date) = name
                .get(..10)
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            {
                years.push(date.year());
            }
            if let Some(date) = safe(&root, &path)
                .and_then(|p| fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
            {
                fallback.push(DateTime::<Utc>::from(date).year());
            }
        }
    }
    if years.is_empty() {
        for path in [&root, &world.join("level.dat")] {
            if let Some(date) = safe(&root, path)
                .and_then(|p| fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
            {
                fallback.push(DateTime::<Utc>::from(date).year());
            }
        }
        years = fallback;
    }
    if let (Some(from), Some(to)) = (years.iter().min(), years.iter().max()) {
        passport.years = Some(Years {
            from: *from,
            to: *to,
        });
    }
    Ok(ScanReport { passport, warnings })
}

pub fn merge(existing: &Passport, scanned: &Passport) -> Passport {
    let mut result = scanned.clone();
    result.name = existing.name.clone();
    result.id = existing.id.clone();
    result.ending = existing.ending.clone();
    result.edited = existing.edited.clone();
    for field in &existing.edited {
        match field.as_str() {
            "schema" => result.schema = existing.schema,
            "minecraft" => result.minecraft = existing.minecraft.clone(),
            "loader" => result.loader = existing.loader.clone(),
            "java" => result.java = existing.java,
            "years" => result.years = existing.years.clone(),
            "players" => result.players = existing.players.clone(),
            "mods" => result.mods = existing.mods.clone(),
            "plugins" => result.plugins = existing.plugins.clone(),
            _ => {}
        }
    }
    result
}
