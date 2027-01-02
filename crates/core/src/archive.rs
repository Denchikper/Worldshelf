use crate::{index, Loader, Passport, Player, Years};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{BufReader, Cursor, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub slug: String,
    pub passport: Passport,
    pub bytes: u64,
    pub favorite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub entry: Entry,
    pub notes: String,
    pub screenshots: Vec<String>,
    pub files: Vec<ArchivedFile>,
    pub directories: Vec<String>,
    pub working_copy: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ArchivedFile {
    pub path: String,
    #[serde(rename(deserialize = "size"))]
    pub bytes: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct ServerList {
    pub servers: Vec<Entry>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Edit {
    pub name: String,
    pub minecraft: Option<String>,
    pub loader: Option<Loader>,
    pub java: Option<u8>,
    pub years: Option<Years>,
    #[serde(default)]
    pub players: Vec<Player>,
    pub ending: Option<String>,
    pub notes: String,
}

#[derive(Deserialize)]
struct StoredPassport {
    #[serde(flatten)]
    passport: Passport,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    favorite: bool,
    cover: Option<String>,
}

// Serialize read-modify-write operations, including their index updates.
static PASSPORT_WRITE: Mutex<()> = Mutex::new(());

fn validate_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !matches!(name, "." | "..")
            && !name.ends_with(['.', ' '])
            && !name
                .chars()
                .any(|ch| ch.is_control() || r#"<>:"/\|?*"#.contains(ch)),
        "Недопустимый компонент пути: {name}"
    );
    Ok(())
}

// The parent is canonical. Check both the directory entry and its resolved path.
pub(crate) fn child(parent: &Path, name: &str, directory: bool) -> Result<Option<PathBuf>> {
    validate_name(name)?;
    let path = parent.join(name);
    let kind = match fs::symlink_metadata(&path) {
        Ok(meta) => meta.file_type(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("Не удалось открыть {name}")),
    };
    ensure!(
        if directory {
            kind.is_dir()
        } else {
            kind.is_file()
        },
        "Недопустимый путь в архиве: {name}"
    );
    let resolved = path.canonicalize()?;
    ensure!(
        resolved.parent() == Some(parent),
        "Путь выходит за пределы каталога: {name}"
    );
    Ok(Some(resolved))
}

pub(crate) fn server_dir(root: &Path, slug: &str) -> Result<PathBuf> {
    validate_name(slug)?;
    ensure!(!slug.starts_with('.'), "Недопустимое имя каталога сервера");
    let root = root.canonicalize().context("Не удалось открыть архив")?;
    let servers = child(&root, "servers", true)?.context("В архиве нет каталога серверов")?;
    child(&servers, slug, true)?.context("Сервер не найден")
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let read = || -> Result<T> { Ok(serde_json::from_reader(BufReader::new(File::open(path)?))?) };
    read().with_context(|| format!("Не удалось прочитать {}", path.display()))
}

fn passport_path(dir: &Path) -> Result<PathBuf> {
    child(dir, "server.json", false)?.context("Паспорт сервера не найден")
}

fn files(dir: &Path) -> Result<Vec<ArchivedFile>> {
    child(dir, "files.json", false)?.map_or_else(|| Ok(Vec::new()), |path| read_json(&path))
}

fn entry(dir: &Path, slug: &str, stored: StoredPassport, files: &[ArchivedFile]) -> Entry {
    Entry {
        slug: slug.into(),
        passport: stored.passport,
        bytes: files
            .iter()
            .fold(0u64, |sum, file| sum.saturating_add(file.bytes)),
        favorite: stored.favorite,
        cover: load_cover(dir, stored.cover),
    }
}

pub fn delete_server(root: &Path, slug: &str) -> Result<()> {
    let _guard = PASSPORT_WRITE
        .lock()
        .map_err(|_| anyhow::anyhow!("Архив занят"))?;
    let root = root.canonicalize()?;
    let dir = server_dir(&root, slug)?;
    let passport: Passport = read_json(&passport_path(&dir)?)?;
    let parent = root
        .parent()
        .context("Не найден родительский каталог архива")?;
    if let Some(runs) = child(parent, "runs", true)? {
        ensure!(runs != root, "Каталог runs занят архивом");
        if let Some(run) = child(&runs, slug, true)? {
            let identity = passport
                .id
                .unwrap_or_else(|| dir.join("server").display().to_string());
            let marker = child(&run, ".worldshelf-id", false)?;
            ensure!(
                marker.map(fs::read_to_string).transpose()?.as_deref() == Some(&identity),
                "Не удалось подтвердить принадлежность рабочей копии {}",
                run.display()
            );
            fs::remove_dir_all(&run).context("Не удалось удалить рабочую копию")?;
        }
    }
    crate::index::remove(&root, slug)?;
    fs::remove_dir_all(&dir).context("Не удалось удалить архив сервера")?;
    Ok(())
}

pub fn list_servers(root: &Path) -> Result<ServerList> {
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(ServerList::default()),
        Err(error) => return Err(error).context("Не удалось открыть архив"),
    };
    let Some(servers) = child(&root, "servers", true)? else {
        return Ok(ServerList::default());
    };
    let mut list = ServerList::default();
    let mut dirs = fs::read_dir(servers)
        .context("Не удалось прочитать каталог серверов")?
        .collect::<std::io::Result<Vec<_>>>()?;
    dirs.sort_by_key(|item| item.file_name());
    for item in dirs {
        let kind = item.file_type()?;
        let name = item.file_name();
        let Some(slug) = name.to_str() else { continue };
        if slug.starts_with('.') || !(kind.is_dir() || kind.is_symlink()) {
            continue;
        }
        let load = || -> Result<Entry> {
            let dir = server_dir(&root, slug)?;
            let stored = read_json(&passport_path(&dir)?)?;
            Ok(entry(&dir, slug, stored, &files(&dir)?))
        };
        match load() {
            Ok(server) => list.servers.push(server),
            Err(error) => list.warnings.push(format!("{slug}: {error:#}")),
        }
    }
    Ok(list)
}

fn screenshots(dir: &Path) -> Result<Vec<String>> {
    let Some(folder) = child(dir, "screenshots", true)? else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for item in fs::read_dir(&folder)? {
        let item = item?;
        if item.file_type()?.is_file() {
            if let Some(name) = item.file_name().to_str() {
                if screenshot_format(Path::new(name)).is_ok() {
                    names.push(name.into());
                }
            }
        }
    }
    names.sort();
    Ok(names)
}

fn working_directory(dir: &Path, slug: &str, passport: &Passport) -> Option<PathBuf> {
    let archive = dir.parent()?.parent()?;
    let runs = child(archive.parent()?, "runs", true).ok()??;
    if runs == archive {
        return None;
    }
    let run = child(&runs, slug, true).ok()??;
    let marker = child(&run, ".worldshelf-id", false).ok()??;
    let identity = passport
        .id
        .clone()
        .unwrap_or_else(|| dir.join("server").display().to_string());
    (fs::read_to_string(marker).ok()? == identity).then_some(run)
}

pub fn working_copy_path(root: &Path, slug: &str) -> Result<PathBuf> {
    let dir = server_dir(root, slug)?;
    let passport = read_json(&passport_path(&dir)?)?;
    working_directory(&dir, slug, &passport)
        .context("Рабочая папка ещё не создана или не принадлежит серверу")
}

fn file_tree(root: PathBuf, include_files: bool) -> Result<(Vec<String>, Vec<ArchivedFile>)> {
    let mut directories = Vec::new();
    let mut files = Vec::new();
    let mut pending = vec![(root, String::new())];
    while let Some((parent, prefix)) = pending.pop() {
        for item in fs::read_dir(parent)? {
            let item = item?;
            let kind = item.file_type()?;
            let name = item.file_name();
            let relative = format!("{prefix}{}", name.to_string_lossy());
            if kind.is_dir() {
                pending.push((item.path(), format!("{relative}/")));
                directories.push(relative);
            } else if include_files && kind.is_file() && relative != ".worldshelf-id" {
                files.push(ArchivedFile {
                    path: format!("server/{relative}"),
                    bytes: item.metadata()?.len(),
                });
            }
        }
    }
    directories.sort();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((directories, files))
}

fn detail(dir: &Path, slug: &str, stored: StoredPassport) -> Result<Detail> {
    let files = files(dir)?;
    let run = working_directory(dir, slug, &stored.passport);
    let notes = stored.notes.clone();
    let entry = entry(dir, slug, stored, &files);
    let (directories, files, working_copy) = if let Some(run) = run {
        let (directories, files) = file_tree(run, true)?;
        (directories, files, true)
    } else {
        let directories = match child(dir, "server", true)? {
            Some(server) => file_tree(server, false)?.0,
            None => Vec::new(),
        };
        (directories, files, false)
    };
    Ok(Detail {
        entry,
        notes,
        screenshots: screenshots(dir)?,
        directories,
        working_copy,
        files,
    })
}

pub fn get_server(root: &Path, slug: &str) -> Result<Detail> {
    let dir = server_dir(root, slug)?;
    detail(&dir, slug, read_json(&passport_path(&dir)?)?)
}

fn persist(root: &Path, slug: &str, path: &Path, value: &Value, passport: &Passport) -> Result<()> {
    write_passport(path, value)?;
    index::upsert(root, slug, passport).context("Паспорт сохранён, но не удалось обновить индекс")
}

fn write_passport(path: &Path, value: &Value) -> Result<()> {
    let parent = path.parent().context("Не найден каталог сервера")?;
    let mut temp = NamedTempFile::new_in(parent).context("Не удалось создать временный паспорт")?;
    serde_json::to_writer_pretty(&mut temp, value).context("Не удалось записать паспорт")?;
    temp.as_file()
        .sync_all()
        .context("Не удалось записать паспорт")?;
    temp.persist(path).context("Не удалось заменить паспорт")?;
    Ok(())
}

pub fn save_server(root: &Path, slug: &str, edit: Edit) -> Result<Detail> {
    ensure!(!edit.name.trim().is_empty(), "Введите название сервера");
    let _guard = PASSPORT_WRITE
        .lock()
        .map_err(|_| anyhow::anyhow!("Не удалось заблокировать запись паспорта"))?;
    let dir = server_dir(root, slug)?;
    let path = passport_path(&dir)?;
    let mut value: Value = read_json(&path)?;
    let old: StoredPassport =
        serde_json::from_value(value.clone()).context("Не удалось прочитать паспорт")?;
    let passport = old.passport;
    let mut edited = passport.edited;

    fn patch<T: PartialEq + Serialize>(
        value: &mut Value,
        edited: &mut Vec<String>,
        field: &str,
        old: T,
        new: T,
    ) -> Result<()> {
        if old != new {
            value[field] = serde_json::to_value(new)?;
            if !edited.iter().any(|name| name == field) {
                edited.push(field.into());
            }
        }
        Ok(())
    }

    patch(&mut value, &mut edited, "name", passport.name, edit.name)?;
    patch(
        &mut value,
        &mut edited,
        "minecraft",
        passport.minecraft,
        edit.minecraft,
    )?;
    patch(
        &mut value,
        &mut edited,
        "loader",
        passport.loader,
        edit.loader,
    )?;
    patch(&mut value, &mut edited, "java", passport.java, edit.java)?;
    patch(&mut value, &mut edited, "years", passport.years, edit.years)?;
    patch(
        &mut value,
        &mut edited,
        "players",
        passport.players,
        edit.players,
    )?;
    patch(
        &mut value,
        &mut edited,
        "ending",
        passport.ending,
        edit.ending,
    )?;
    patch(&mut value, &mut edited, "notes", old.notes, edit.notes)?;
    if !edited.is_empty() {
        value["edited"] = serde_json::to_value(edited)?;
    }
    let stored: StoredPassport = serde_json::from_value(value.clone())?;
    let result = detail(&dir, slug, stored)?;
    persist(root, slug, &path, &value, &result.entry.passport)?;
    Ok(result)
}

pub fn set_favorite(root: &Path, slug: &str, favorite: bool) -> Result<Entry> {
    let _guard = PASSPORT_WRITE
        .lock()
        .map_err(|_| anyhow::anyhow!("Не удалось заблокировать запись паспорта"))?;
    let dir = server_dir(root, slug)?;
    let path = passport_path(&dir)?;
    let mut value: Value = read_json(&path)?;
    let mut stored: StoredPassport =
        serde_json::from_value(value.clone()).context("Не удалось прочитать паспорт")?;
    value["favorite"] = Value::Bool(favorite);
    stored.favorite = favorite;
    let result = entry(&dir, slug, stored, &files(&dir)?);
    persist(root, slug, &path, &value, &result.passport)?;
    Ok(result)
}

fn screenshot_format(path: &Path) -> Result<ImageFormat> {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    if ext.eq_ignore_ascii_case("png") {
        Ok(ImageFormat::Png)
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        Ok(ImageFormat::Jpeg)
    } else {
        anyhow::bail!("Выберите изображение PNG или JPEG")
    }
}

fn read_image(path: &Path, format: ImageFormat) -> Result<Vec<u8>> {
    let data = fs::read(path).context("Не удалось прочитать изображение")?;
    ImageReader::with_format(Cursor::new(&data), format)
        .decode()
        .context("Файл не является корректным изображением выбранного формата")?;
    Ok(data)
}

pub fn add_screenshot(root: &Path, slug: &str, source: &Path) -> Result<String> {
    let dir = server_dir(root, slug)?;
    let format = screenshot_format(source)?;
    ensure!(
        fs::symlink_metadata(source)
            .context("Не удалось открыть выбранное изображение")?
            .is_file(),
        "Выберите обычный файл изображения"
    );
    let data = read_image(source, format)?;

    match fs::create_dir(dir.join("screenshots")) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error).context("Не удалось создать каталог скриншотов"),
    }
    let folder = child(&dir, "screenshots", true)?.context("Каталог скриншотов не найден")?;
    let ext = if format == ImageFormat::Png {
        "png"
    } else {
        "jpg"
    };
    let name = format!("{}.{ext}", Uuid::new_v4());
    let mut temp = NamedTempFile::new_in(&folder).context("Не удалось создать скриншот")?;
    temp.write_all(&data)
        .context("Не удалось записать скриншот")?;
    temp.persist_noclobber(folder.join(&name))
        .context("Не удалось сохранить скриншот")?;
    Ok(name)
}

pub fn read_screenshot(root: &Path, slug: &str, name: &str) -> Result<String> {
    validate_name(name)?;
    let format = screenshot_format(Path::new(name))?;
    let dir = server_dir(root, slug)?;
    let folder = child(&dir, "screenshots", true)?.context("Каталог скриншотов не найден")?;
    let path = child(&folder, name, false)?.context("Скриншот не найден")?;
    let data = read_image(&path, format)?;
    Ok(format!(
        "data:{};base64,{}",
        format.to_mime_type(),
        STANDARD.encode(data)
    ))
}

fn valid_preset(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn png_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(bytes))
}

fn load_cover(dir: &Path, cover: Option<String>) -> Option<String> {
    let id = cover?;
    if id != "cover.png" {
        return valid_preset(&id).then_some(id);
    }
    // A missing or unreadable cover must not hide the server.
    let path = child(dir, &id, false).ok()??;
    if fs::metadata(&path).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    bytes
        .starts_with(b"\x89PNG\r\n\x1a\n")
        .then(|| png_url(&bytes))
}

fn cover_png(source: &Path) -> Result<Vec<u8>> {
    let format = screenshot_format(source)?;
    ensure!(
        fs::symlink_metadata(source)?.is_file(),
        "Выберите файл PNG или JPEG"
    );
    let mut decoder = ImageReader::with_format(BufReader::new(File::open(source)?), format)
        .into_decoder()
        .context("Не удалось открыть изображение")?;
    let orientation = decoder.orientation()?;
    let mut image =
        image::DynamicImage::from_decoder(decoder).context("Не удалось прочитать изображение")?;
    image.apply_orientation(orientation);
    if image.width() > 1080 || image.height() > 720 {
        image = image.thumbnail(1080, 720);
    }
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image.into_rgba8()).write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub fn preview_cover(source: &Path) -> Result<String> {
    Ok(png_url(&cover_png(source)?))
}

pub fn set_cover(
    root: &Path,
    slug: &str,
    preset: Option<&str>,
    source: Option<&Path>,
) -> Result<Entry> {
    ensure!(
        preset.is_none() || source.is_none(),
        "Выберите одну обложку"
    );
    if let Some(id) = preset {
        ensure!(valid_preset(id), "Недопустимое имя обложки");
    }
    let png = source.map(cover_png).transpose()?;
    let _guard = PASSPORT_WRITE
        .lock()
        .map_err(|_| anyhow::anyhow!("Не удалось заблокировать запись паспорта"))?;
    let dir = server_dir(root, slug)?;
    let path = passport_path(&dir)?;
    let mut value: Value = read_json(&path)?;
    let mut stored: StoredPassport = serde_json::from_value(value.clone())?;
    let records = files(&dir)?;
    let had_photo = stored.cover.as_deref() == Some("cover.png");
    let old_photo = if had_photo {
        child(&dir, "cover.png", false)?
    } else {
        None
    };
    let selected = if let Some(bytes) = png {
        let mut temp = NamedTempFile::new_in(&dir)?;
        temp.write_all(&bytes)?;
        let target = dir.join("cover.png");
        if had_photo {
            temp.persist(target)?;
            return Ok(entry(&dir, slug, stored, &records));
        }
        temp.persist_noclobber(target)
            .context("Не удалось создать cover.png без перезаписи существующего файла")?;
        Some("cover.png")
    } else {
        preset
    };
    stored.cover = selected.map(str::to_owned);
    if let Some(id) = selected {
        value["cover"] = Value::String(id.into());
    } else if let Some(object) = value.as_object_mut() {
        object.remove("cover");
    }
    // Covers are not indexed. A failed passport write must leave the previous choice usable.
    if let Err(error) = write_passport(&path, &value) {
        if source.is_some() {
            let _ = fs::remove_file(dir.join("cover.png"));
        }
        return Err(error);
    }
    if let Some(old) = old_photo {
        fs::remove_file(old).context("Обложка изменена, но прежнее фото не удалось удалить")?;
    }
    Ok(entry(&dir, slug, stored, &records))
}
