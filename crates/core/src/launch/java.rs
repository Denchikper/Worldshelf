use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const JAVA: &str = if cfg!(windows) { "java.exe" } else { "java" };

fn major(output: &str) -> Option<u8> {
    let v = output
        .lines()
        .find_map(|line| line.split_once("version \""))?
        .1;
    v.strip_prefix("1.")
        .unwrap_or(v)
        .split(['.', '"', '-'])
        .next()?
        .parse()
        .ok()
}

pub(super) fn matches(path: &Path, version: u8) -> bool {
    path.is_file()
        && Command::new(path)
            .arg("-version")
            .output()
            .is_ok_and(|out| {
                out.status.success()
                    && major(&String::from_utf8_lossy(&out.stderr)) == Some(version)
            })
}

fn executable(home: &Path) -> PathBuf {
    let bundle = home.join("Contents/Home");
    if bundle.is_dir() {
        bundle
    } else {
        home.to_owned()
    }
    .join("bin")
    .join(JAVA)
}

pub(super) fn find(root: &Path, version: u8) -> Option<PathBuf> {
    // Only execute the portable runtime after the user confirms launch.
    let cached = executable(&root.join(format!("runtimes/java-{version}")));
    if cached.is_file() {
        return Some(cached);
    }
    let mut candidates = Vec::new();
    if let Some(home) = env::var_os("JAVA_HOME") {
        candidates.push(executable(Path::new(&home)));
    }
    let mut dirs = vec![
        PathBuf::from("/Library/Java/JavaVirtualMachines"),
        PathBuf::from("/usr/lib/jvm"),
    ];
    if let Some(home) = env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Java/JavaVirtualMachines"));
    }
    if let Some(programs) = env::var_os("ProgramFiles") {
        for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Amazon Corretto"] {
            dirs.push(Path::new(&programs).join(vendor));
        }
    }
    for dir in dirs {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            candidates.push(executable(&entry.path()));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        candidates.extend(
            env::split_paths(&path)
                .filter(|dir| {
                    dir.is_absolute()
                        && !(cfg!(target_os = "macos") && dir == Path::new("/usr/bin"))
                })
                .map(|dir| dir.join(JAVA)),
        );
    }
    candidates
        .into_iter()
        .find(|p| p.is_absolute() && matches(p, version))
}

#[derive(Deserialize)]
struct Asset {
    binary: Binary,
}
#[derive(Deserialize)]
struct Binary {
    package: Package,
}
#[derive(Deserialize)]
struct Package {
    link: String,
    checksum: String,
}

pub(super) fn install(root: &Path, version: u8) -> Result<PathBuf> {
    let os = match env::consts::OS {
        "macos" => "mac",
        "windows" => "windows",
        _ => "linux",
    };
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        _ => anyhow::bail!("Архитектура не поддерживается"),
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let mut package = None;
    for kind in ["jre", "jdk"] {
        let url = format!("https://api.adoptium.net/v3/assets/latest/{version}/hotspot?architecture={arch}&image_type={kind}&os={os}&vendor=eclipse");
        let assets: Vec<Asset> = agent.get(url).call()?.body_mut().read_json()?;
        if let Some(asset) = assets.into_iter().next() {
            package = Some(asset.binary.package);
            break;
        }
    }
    let package = package.with_context(|| {
        format!("Temurin {version} недоступна для этой системы. Установите Java вручную.")
    })?;
    ensure!(
        package.link.starts_with("https://github.com/adoptium/"),
        "Неизвестный источник Temurin"
    );
    let base = super::directory(root, "runtimes")?;
    let dest = base.join(format!("java-{version}"));
    ensure!(
        !dest.try_exists()?,
        "Проверьте установленную Java в {}",
        dest.display()
    );
    let tmp = tempfile::tempdir_in(base)?;
    let archive = tmp.path().join("download");
    let mut file = fs::File::create(&archive)?;
    io::copy(
        &mut agent.get(&package.link).call()?.body_mut().as_reader(),
        &mut file,
    )?;
    drop(file);
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(&archive)?, &mut digest)?;
    ensure!(
        hex::encode(digest.finalize()) == package.checksum,
        "Не совпала контрольная сумма Temurin"
    );
    let unpack = tmp.path().join("unpacked");
    fs::create_dir(&unpack)?;
    if cfg!(windows) {
        zip::ZipArchive::new(fs::File::open(archive)?)?.extract(&unpack)?;
    } else {
        ensure!(
            Command::new("/usr/bin/tar")
                .arg("-xf")
                .arg(archive)
                .arg("-C")
                .arg(&unpack)
                .status()?
                .success(),
            "Не удалось распаковать Temurin"
        );
    }
    let home = fs::read_dir(unpack)?
        .next()
        .context("Пустой архив Temurin")??
        .path();
    ensure!(
        matches(&executable(&home), version),
        "Не удалось проверить Java {version}"
    );
    fs::rename(home, &dest)?;
    Ok(executable(&dest))
}

#[test]
fn java_versions() {
    assert_eq!(major("java version \"1.8.0_402\""), Some(8));
    assert_eq!(major("openjdk version \"21.0.4\" 2024"), Some(21));
    assert_eq!(major("unknown"), None);
}
