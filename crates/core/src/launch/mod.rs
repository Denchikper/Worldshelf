mod java;
use crate::archive::{child, get_server, server_dir};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

const FORGE: &str = "libraries/net/minecraftforge/forge";
const SCRIPTS: [&str; 2] = if cfg!(windows) {
    ["run.bat", "run.sh"]
} else {
    ["run.sh", "run.bat"]
};

// Read the installer command, never run the surrounding shell or batch code.
fn forge_version(script: &str) -> Option<&str> {
    script.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let java = words.next()?.trim_start_matches('@');
        if !matches!(java, "java" | "java.exe") || words.next()? != "@user_jvm_args.txt" {
            return None;
        }
        let path = words
            .next()?
            .strip_prefix('@')?
            .strip_prefix(FORGE)?
            .strip_prefix('/')?;
        let (version, file) = path.split_once('/')?;
        if !matches!(file, "unix_args.txt" | "win_args.txt")
            || !words.all(|arg| matches!(arg, "\"$@\"" | "$@" | "%*" | "nogui" | "--nogui"))
        {
            return None;
        }
        (!matches!(version, "" | "." | "..")).then_some(version)
    })
}

pub(crate) fn forge_script(dir: &Path) -> Option<(&'static str, String)> {
    SCRIPTS.into_iter().find_map(|name| {
        let path = dir.join(name);
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > 65536 {
            return None;
        }
        let script = fs::read_to_string(path).ok()?.replace('\\', "/");
        Some((name, forge_version(&script)?.to_owned()))
    })
}

fn arguments(dir: &Path, launcher: &str) -> Result<Vec<String>> {
    let path = child(dir, launcher, false)?.context("Файл запуска не найден")?;
    if !SCRIPTS.contains(&launcher) {
        return Ok(vec!["-jar".into(), launcher.into()]);
    }
    let script = fs::read_to_string(path)?.replace('\\', "/");
    let version = forge_version(&script).context("Не удалось прочитать команду Forge")?;
    child(dir, "user_jvm_args.txt", false)?.context("Нет user_jvm_args.txt")?;
    let mut folder = dir.to_owned();
    for part in FORGE.split('/').chain([version]) {
        folder = child(&folder, part, true)?.context("Не найдены библиотеки Forge")?;
    }
    let file = if cfg!(windows) {
        "win_args.txt"
    } else {
        "unix_args.txt"
    };
    child(&folder, file, false)?
        .with_context(|| format!("Для этой системы нужен {file} в {}", folder.display()))?;
    Ok(vec![
        "@user_jvm_args.txt".into(),
        format!("@{FORGE}/{version}/{file}"),
    ])
}

fn directory(parent: &Path, name: &str) -> Result<PathBuf> {
    if let Some(dir) = child(parent, name, true)? {
        return Ok(dir);
    }
    let dir = parent.join(name);
    fs::create_dir(&dir)?;
    Ok(dir)
}

#[derive(Serialize)]
pub struct LaunchInfo {
    pub java: u8,
    pub installed: bool,
    pub launchers: Vec<String>,
    pub directory: PathBuf,
    #[serde(skip)]
    source: PathBuf,
    #[serde(skip)]
    identity: String,
    #[serde(skip)]
    executable: Option<PathBuf>,
}

pub fn inspect(root: &Path, slug: &str) -> Result<LaunchInfo> {
    let root = root.canonicalize()?;
    let passport = get_server(&root, slug)?.entry.passport;
    let java = passport
        .java
        .or_else(|| passport.minecraft.as_deref().and_then(crate::java_version))
        .context("Укажите версию Java в паспорте сервера")?;
    let server = server_dir(&root, slug)?;
    let source = child(&server, "server", true)?.context("Нет файлов сервера")?;
    let identity = passport.id.unwrap_or_else(|| source.display().to_string());
    let runs = directory(
        root.parent().context("Не найден каталог программы")?,
        "runs",
    )?;
    ensure!(runs != root, "Каталог runs занят архивом");
    let directory = child(&runs, slug, true)?.unwrap_or_else(|| runs.join(slug));
    let dir = if directory.exists() {
        let marker = child(&directory, ".worldshelf-id", false)?;
        ensure!(
            marker.map(fs::read_to_string).transpose()?.as_deref() == Some(&identity),
            "Папка {} уже занята другой копией",
            directory.display()
        );
        &directory
    } else {
        &source
    };
    let mut launchers: Vec<_> = crate::jar_files(dir, "")
        .into_iter()
        .filter_map(|(p, _)| p.file_name()?.to_str().map(str::to_owned))
        .filter(|s| !s.to_lowercase().contains("installer"))
        .collect();
    launchers.sort_by_key(|s| {
        let name = s.to_lowercase();
        if name.starts_with("fabric-server")
            || name.starts_with("quilt-server")
            || name.starts_with("forge-")
        {
            0
        } else if name == "server.jar" {
            1
        } else {
            2
        }
    });
    if let Some((script, _)) = forge_script(dir) {
        launchers.insert(0, script.into());
    }
    ensure!(
        !launchers.is_empty(),
        "Не найден исполняемый JAR или стандартный скрипт Forge (run.sh, run.bat)"
    );
    let executable = java::find(&root, java);
    Ok(LaunchInfo {
        java,
        installed: executable.is_some(),
        executable,
        source,
        identity,
        launchers,
        directory,
    })
}

fn copy(source: &Path, dest: &Path) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = dest.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else {
            ensure!(
                kind.is_file(),
                "Недопустимый файл: {}",
                entry.path().display()
            );
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

pub fn read_log(root: &Path, slug: &str) -> Result<String> {
    use std::io::Read;
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let directory = inspect(root, slug)?.directory;
    let path = child(&directory, "worldshelf.log", false)?.context("Журнал запуска не найден")?;
    let mut bytes = Vec::new();
    fs::File::open(&path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Журнал больше 16 МиБ. Откройте файл {}",
        path.display()
    );
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn start(root: &Path, slug: &str, launcher: &str, eula: bool, download: bool) -> Result<Child> {
    start_with_log(root, slug, launcher, eula, download).map(|(child, _)| child)
}

pub fn start_with_log(
    root: &Path,
    slug: &str,
    launcher: &str,
    eula: bool,
    download: bool,
) -> Result<(Child, fs::File)> {
    ensure!(eula, "Требуется согласие с EULA Minecraft");
    let root = root.canonicalize()?;
    let info = inspect(&root, slug)?;
    ensure!(
        info.launchers.iter().any(|name| name == launcher),
        "Недопустимый файл запуска"
    );
    let dir = if info.directory.exists() {
        &info.directory
    } else {
        &info.source
    };
    let args = arguments(dir, launcher)?;
    let java = match info.executable {
        Some(path) => {
            if path.starts_with(&root) {
                ensure!(
                    java::matches(&path, info.java),
                    "Проверьте Java в {}",
                    path.display()
                );
            }
            path
        }
        None if download => java::install(&root, info.java)?,
        None => anyhow::bail!("Не найдена Java {}", info.java),
    };
    let dest = info.directory;
    if !dest.try_exists()? {
        let tmp = tempfile::tempdir_in(dest.parent().unwrap())?;
        copy(&info.source, tmp.path())?;
        fs::write(tmp.path().join(".worldshelf-id"), info.identity)?;
        let mut properties = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(tmp.path().join("server.properties"))?;
        writeln!(
            properties,
            "\n\nserver-ip=127.0.0.1\nenable-rcon=false\nenable-query=false"
        )?;
        drop(properties);
        fs::rename(tmp.path(), &dest)?;
    }
    let mut eula_file = tempfile::NamedTempFile::new_in(&dest)?;
    writeln!(eula_file, "eula=true")?;
    eula_file.persist(dest.join("eula.txt"))?;
    let log = tempfile::NamedTempFile::new_in(&dest)?;
    let reader = log.reopen()?;
    let log = log.persist(dest.join("worldshelf.log"))?;
    let mut command = Command::new(java);
    // Cargo's fallback paths can overflow the error buffer in older JNA on macOS.
    #[cfg(target_os = "macos")]
    command.env_remove("DYLD_FALLBACK_LIBRARY_PATH");
    let child = command
        .current_dir(&dest)
        .args(args)
        .arg("nogui")
        .stdin(Stdio::piped())
        .stderr(log.try_clone()?)
        .stdout(log)
        .spawn()
        .context("Не удалось запустить Java")?;
    Ok((child, reader))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_consent_and_foreign_copy() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("archive");
        let server = root.join("servers/demo");
        fs::create_dir_all(server.join("server"))?;
        fs::write(
            server.join("server.json"),
            r#"{"name":"demo","java":17,"id":"one"}"#,
        )?;
        fs::write(server.join("server/server.jar"), [])?;
        assert!(start(&root, "demo", "server.jar", false, true).is_err());
        assert!(!temp.path().join("runs").exists());
        let dest = temp.path().join("runs/demo");
        fs::create_dir_all(&dest)?;
        fs::write(dest.join(".worldshelf-id"), "two")?;
        assert!(inspect(&root, "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("занята"));
        assert!(!dest.join("eula.txt").exists());
        Ok(())
    }
}
