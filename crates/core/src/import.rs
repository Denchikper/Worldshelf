use crate::{index, modrinth, modrinth::ModrinthApi, scan, Passport};
use anyhow::{bail, ensure, Context, Result};
use filetime::{set_file_mtime, FileTime};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::{self, File, Metadata},
    io::{self, BufWriter, ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
};
use tempfile::{Builder, TempDir};
use uuid::Uuid;
use zip::ZipArchive;

#[derive(Default)]
pub struct ImportOptions<'a> {
    pub name: Option<String>,
    pub modrinth: Option<&'a dyn ModrinthApi>,
    pub curseforge: bool,
}

#[derive(Debug)]
pub struct ImportReport {
    pub slug: String,
    pub passport: Passport,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
struct FileRecord {
    path: String,
    size: u64,
    sha256: String,
}

pub fn import(source: &Path, archive: &Path, opts: &ImportOptions<'_>) -> Result<ImportReport> {
    let source_type = fs::symlink_metadata(source)
        .with_context(|| format!("Cannot open {}", source.display()))?
        .file_type();
    let is_zip = source_type.is_file()
        && source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    ensure!(
        source_type.is_dir() || is_zip,
        "Source must be a server folder or a .zip file"
    );
    let source_root = source.canonicalize()?;
    let name = opts.name.clone().unwrap_or_else(|| {
        let path = if source.file_name().is_some() {
            source
        } else {
            &source_root
        };
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });

    let archive = archive_path(archive)?;
    let servers = archive.join("servers");
    if source_type.is_dir() {
        let folded_source = source_root.to_string_lossy().to_lowercase();
        ensure!(
            !servers.starts_with(&source_root)
                && !(cfg!(any(target_os = "macos", windows))
                    && servers.ancestors().any(|parent| {
                        parent.to_string_lossy().to_lowercase() == folded_source
                    })),
            "Archive cannot write inside the source folder"
        );
    }
    fs::create_dir_all(&archive)?;
    let mut warnings = Vec::new();
    let extracted = if is_zip {
        Some(extract_zip(&source_root, &archive, &mut warnings)?)
    } else {
        None
    };
    let root = server_root(
        extracted
            .as_ref()
            .map_or(source_root.as_path(), |dir| dir.path()),
    )?;
    if !is_zip {
        check_space(&archive, source_size(&root)?)?;
    }
    create_archive_dir(&servers)?;
    let (slug, partial) = reserve_slug(&servers, &sanitize_slug(&name))?;
    let copy = partial.path().join("server");
    let mut files = Vec::new();
    copy_tree(&root, &copy, Path::new("server"), &mut files, &mut warnings)?;
    if let Some(extracted) = extracted {
        extracted
            .close()
            .context("Cannot clean up ZIP extraction")?;
    }

    let report = scan(&copy)?;
    warnings.extend(report.warnings);
    let mut passport = report.passport;
    passport.name = name;
    passport.id = Some(Uuid::new_v4().to_string());
    for item in passport.mods.iter_mut().chain(&mut passport.plugins) {
        item.file.insert_str(0, "server/");
    }
    if let Some(api) = opts.modrinth {
        warnings.extend(modrinth::identify(&mut passport, api));
    }
    if opts.curseforge {
        match std::env::var("CURSEFORGE_API_KEY") {
            Ok(key) if !key.trim().is_empty() => {
                warnings.extend(crate::curseforge::identify(
                    &mut passport,
                    partial.path(),
                    key.trim(),
                ));
            }
            _ => warnings
                .push("CurseForge: задайте CURSEFORGE_API_KEY перед запуском Worldshelf".into()),
        }
    }
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    write_json(&partial.path().join("server.json"), &passport)?;
    write_json(&partial.path().join("files.json"), &files)?;
    fs::rename(partial.path(), servers.join(&slug)).context("Cannot publish imported server")?;
    let _ = partial.keep();

    if let Err(e) = index::upsert(&archive, &slug, &passport) {
        warnings.push(format!("Cannot update index.sqlite: {e:#}"));
    }
    Ok(ImportReport {
        slug,
        passport,
        warnings,
    })
}

// Resolve existing ancestors before creating directories, including symlinks and '..'.
fn archive_path(path: &Path) -> Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(_) => {
                resolved.push(component);
                match resolved.canonicalize() {
                    Ok(real) => resolved = real,
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(e).context("Cannot resolve archive path"),
                }
            }
            _ => resolved.push(component),
        }
    }
    Ok(resolved)
}

fn create_archive_dir(path: &Path) -> Result<()> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists && fs::symlink_metadata(path)?.is_dir() => {
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("Cannot create {}", path.display())),
    }
}

fn server_root(start: &Path) -> Result<PathBuf> {
    let mut queue = VecDeque::from([(start.to_path_buf(), 0)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if crate::launch::forge_script(&dir).is_some() {
            return Ok(dir);
        }
        let mut entries = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_unstable_by_key(|entry| entry.file_name());
        let mut children = Vec::new();
        for entry in entries {
            let kind = entry.file_type()?;
            if kind.is_file()
                && (entry.file_name() == "server.properties"
                    || entry
                        .path()
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("jar")))
            {
                return Ok(dir);
            }
            if kind.is_dir() {
                let child = entry.path();
                match fs::symlink_metadata(child.join("level.dat")) {
                    Ok(meta) if meta.is_file() => return Ok(dir),
                    Ok(_) => {}
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
                children.push(child);
            }
        }
        if depth < 3 {
            queue.extend(children.into_iter().map(|child| (child, depth + 1)));
        }
    }
    bail!("Cannot find a server root in {}", start.display())
}

fn source_size(dir: &Path) -> Result<u64> {
    let mut size = 0u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            size = size.saturating_add(source_size(&entry.path())?);
        } else if meta.is_file() {
            size = size.saturating_add(meta.len());
        }
    }
    Ok(size)
}

fn check_space(archive: &Path, size: u64) -> Result<()> {
    let required = size.saturating_add(size.div_ceil(20));
    let available = fs4::available_space(archive).context("Cannot check archive free space")?;
    ensure!(
        available >= required,
        "Insufficient archive space: {} bytes available, {} bytes required (including 5% overhead)",
        available,
        required
    );
    Ok(())
}

fn extract_zip(source: &Path, archive: &Path, warnings: &mut Vec<String>) -> Result<TempDir> {
    let mut zip = ZipArchive::new(File::open(source)?).context("Cannot open ZIP archive")?;
    let mut size = 0u64;
    for i in 0..zip.len() {
        size = size.saturating_add(zip.by_index_raw(i)?.size());
    }
    check_space(archive, size.saturating_mul(2))?;

    let temp = archive.join(".tmp");
    create_archive_dir(&temp)?;
    let extracted = tempfile::tempdir_in(&temp)?;
    let mut dir_mtimes = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name();
        let components = name.split(['/', '\\']);
        ensure!(
            entry.enclosed_name().is_some()
                && !name.starts_with(['/', '\\'])
                && !components
                    .clone()
                    .any(|part| part == ".." || has_drive_prefix(part))
                && (!cfg!(windows) || !components.clone().any(invalid_windows_zip_component)),
            "Unsafe ZIP path: {name:?}"
        );
        if entry.is_symlink() {
            warnings.push(format!("Skipped ZIP symlink: {name}"));
            continue;
        }
        // macOS Finder adds AppleDouble metadata that is not part of the server.
        if name.starts_with("__MACOSX/") {
            continue;
        }
        let path = extracted.path().join(components.collect::<PathBuf>());
        let mtime = entry.last_modified().and_then(|date| {
            let utc = chrono::NaiveDate::from_ymd_opt(
                date.year().into(),
                date.month().into(),
                date.day().into(),
            )?
            .and_hms_opt(
                date.hour().into(),
                date.minute().into(),
                date.second().into(),
            )?
            .and_utc();
            Some(FileTime::from_unix_time(utc.timestamp(), 0))
        });
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            if let Some(mtime) = mtime {
                dir_mtimes.push((path, mtime));
            }
        } else {
            fs::create_dir_all(path.parent().context("ZIP entry has no parent")?)?;
            let mut out = File::create_new(&path)
                .with_context(|| format!("Cannot extract ZIP entry {name:?}"))?;
            let expected = entry.size();
            let written = io::copy(
                &mut entry.by_ref().take(expected.saturating_add(1)),
                &mut out,
            )?;
            ensure!(
                written == expected,
                "ZIP entry has an incorrect size: {}",
                path.display()
            );
            if let Some(mtime) = mtime {
                set_file_mtime(&path, mtime)?;
            }
        }
    }
    for (path, mtime) in dir_mtimes {
        set_file_mtime(path, mtime)?;
    }
    Ok(extracted)
}

fn has_drive_prefix(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn invalid_windows_zip_component(part: &str) -> bool {
    part != "." && (part.ends_with(['.', ' ']) || part.contains(':') || reserved_name(part))
}

fn reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default().trim_end();
    let upper = base.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || upper
            .strip_prefix("COM")
            .or_else(|| upper.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

fn sanitize_slug(name: &str) -> String {
    let stripped: String = name
        .chars()
        .filter(|&ch| !ch.is_control() && !r#"<>:"/\|?*"#.contains(ch))
        .collect();
    let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut slug = slug_with_suffix(collapsed.trim_start_matches(['.', ' ']), "");
    if slug.is_empty() {
        return "server".into();
    }
    if reserved_name(&slug) {
        let dot = slug.find('.').unwrap_or(slug.len());
        slug.insert_str(dot, "-server");
        slug = slug_with_suffix(&slug, "");
    }
    slug
}

fn slug_with_suffix(base: &str, suffix: &str) -> String {
    // Leave room for the staging name on filesystems with a 255-byte component limit.
    let max_bytes = 255 - ".".len() - ".partial".len() - suffix.len();
    let mut prefix = String::new();
    for ch in base.chars().take(64 - suffix.len()) {
        if prefix.len() + ch.len_utf8() > max_bytes {
            break;
        }
        prefix.push(ch);
    }
    prefix.truncate(prefix.trim_end_matches(['.', ' ']).len());
    prefix.push_str(suffix);
    prefix
}

fn reserve_slug(servers: &Path, base: &str) -> Result<(String, TempDir)> {
    for number in 1.. {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("-{number}")
        };
        let slug = slug_with_suffix(base, &suffix);
        let staging = format!(".{slug}.partial");
        if slug_taken(servers, &slug, &staging, false)? {
            continue;
        }
        let partial = match Builder::new()
            .prefix(&staging)
            .rand_bytes(0)
            .tempdir_in(servers)
        {
            Ok(dir) => dir,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).context("Cannot create partial import directory"),
        };
        // Recheck after reservation in case another import published or reserved a case variant.
        if !slug_taken(servers, &slug, &staging, true)? {
            return Ok((slug, partial));
        }
    }
    unreachable!()
}

fn slug_taken(servers: &Path, slug: &str, staging: &str, reserved: bool) -> Result<bool> {
    match fs::symlink_metadata(servers.join(slug)) {
        Ok(_) => return Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let folded_slug = slug.to_lowercase();
    let folded_staging = staging.to_lowercase();
    for entry in fs::read_dir(servers)? {
        let name = entry?.file_name();
        let name = name.to_string_lossy();
        if reserved && name == staging {
            continue;
        }
        let folded = name.to_lowercase();
        if folded == folded_slug || folded == folded_staging {
            return Ok(true);
        }
    }
    Ok(false)
}

fn copy_tree(
    source: &Path,
    dest: &Path,
    relative: &Path,
    files: &mut Vec<FileRecord>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let meta = fs::symlink_metadata(source)?;
    if meta.file_type().is_symlink() {
        warnings.push(format!("Skipped symlink: {}", relative.display()));
    } else if meta.is_dir() {
        fs::create_dir(dest)?;
        for entry in fs::read_dir(source)? {
            let name = entry?.file_name();
            copy_tree(
                &source.join(&name),
                &dest.join(&name),
                &relative.join(name),
                files,
                warnings,
            )?;
        }
        set_file_mtime(dest, FileTime::from_last_modification_time(&meta))?;
    } else {
        ensure!(
            meta.is_file(),
            "Cannot copy special file {}",
            source.display()
        );
        files.push(copy_file(source, dest, relative, &meta)?);
    }
    Ok(())
}

fn copy_file(source: &Path, dest: &Path, relative: &Path, meta: &Metadata) -> Result<FileRecord> {
    let path = relative
        .iter()
        .map(|part| part.to_str().context("File path is not valid Unicode"))
        .collect::<Result<Vec<_>>>()?
        .join("/");
    let mut input =
        File::open(source).with_context(|| format!("Cannot open {}", source.display()))?;
    let mut output = File::create_new(dest)?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buf = [0; 65536];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        size += n as u64;
    }
    set_file_mtime(dest, FileTime::from_last_modification_time(meta))?;
    Ok(FileRecord {
        path,
        size,
        sha256: hex::encode(hash.finalize()),
    })
}

fn write_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut file = BufWriter::new(File::create_new(path)?);
    serde_json::to_writer_pretty(&mut file, data)?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}
