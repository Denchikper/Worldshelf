mod console;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use worldshelf_core::plugin_catalog;
use worldshelf_core::{
    archive::{self, Detail, Edit, Entry, ServerList},
    import::{self, ImportOptions},
    launch,
    modrinth::{HttpModrinth, ModrinthApi},
};

#[derive(Deserialize)]
struct Slug {
    slug: String,
}

#[derive(Deserialize)]
struct Import {
    source: PathBuf,
    name: Option<String>,
    modrinth: bool,
}

#[derive(Serialize)]
struct Imported {
    slug: String,
    warnings: Vec<String>,
}

#[derive(Deserialize)]
struct Save {
    slug: String,
    edit: Edit,
}

#[derive(Deserialize)]
struct Favorite {
    slug: String,
    favorite: bool,
}

#[derive(Deserialize)]
struct AddScreenshot {
    slug: String,
    source: PathBuf,
}

#[derive(Deserialize)]
struct ReadScreenshot {
    slug: String,
    name: String,
}

fn archive_root() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("WORLDSHELF_ARCHIVE").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe().context("Не удалось определить путь к программе")?;
    let dir = exe.parent().context("Не найден каталог программы")?;
    // In a macOS application bundle, keep the archive beside the .app.
    let dir = match dir.ancestors().nth(2) {
        Some(bundle)
            if cfg!(target_os = "macos")
                && dir.ends_with("Contents/MacOS")
                && bundle.extension().is_some_and(|ext| ext == "app") =>
        {
            bundle.parent().context("Не найден каталог программы")?
        }
        _ => dir,
    };
    Ok(dir.join("archive"))
}

async fn archive_operation<T: Send + 'static>(
    operation: &'static str,
    run: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || run(&archive_root()?))
        .await
        .map_err(|error| format!("{operation}: {error}"))?
        .map_err(|error| format!("{operation}: {error:#}"))
}

#[tauri::command]
async fn list_servers() -> Result<ServerList, String> {
    archive_operation("Не удалось загрузить архив", archive::list_servers).await
}

#[tauri::command]
async fn get_server(payload: Slug) -> Result<Detail, String> {
    archive_operation(
        "Не удалось открыть сервер",
        move |root| archive::get_server(root, &payload.slug),
    )
    .await
}

#[tauri::command]
async fn import_server(payload: Import) -> Result<Imported, String> {
    archive_operation(
        "Не удалось импортировать сервер",
        move |root| {
            let api = payload.modrinth.then(HttpModrinth::default);
            let options = ImportOptions {
                name: payload
                    .name
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty()),
                modrinth: api.as_ref().map(|api| api as &dyn ModrinthApi),
            };
            let report = import::import(&payload.source, root, &options)?;
            Ok(Imported {
                slug: report.slug,
                warnings: report.warnings,
            })
        },
    )
    .await
}

#[tauri::command]
async fn save_server(payload: Save) -> Result<Detail, String> {
    archive_operation(
        "Ошибка сохранения сервера",
        move |root| archive::save_server(root, &payload.slug, payload.edit),
    )
    .await
}

#[tauri::command]
async fn set_favorite(payload: Favorite) -> Result<Entry, String> {
    archive_operation(
        "Не удалось изменить избранное",
        move |root| archive::set_favorite(root, &payload.slug, payload.favorite),
    )
    .await
}

#[tauri::command]
async fn add_screenshot(payload: AddScreenshot) -> Result<String, String> {
    archive_operation(
        "Не удалось добавить скриншот",
        move |root| archive::add_screenshot(root, &payload.slug, &payload.source),
    )
    .await
}

#[tauri::command]
async fn read_screenshot(payload: ReadScreenshot) -> Result<String, String> {
    archive_operation(
        "Не удалось открыть скриншот",
        move |root| archive::read_screenshot(root, &payload.slug, &payload.name),
    )
    .await
}

#[derive(Deserialize)]
struct CoverChoice {
    slug: String,
    preset: Option<String>,
    source: Option<PathBuf>,
}

#[derive(Deserialize)]
struct CoverPreview {
    source: PathBuf,
}

#[tauri::command]
async fn preview_cover(payload: CoverPreview) -> Result<String, String> {
    archive_operation(
        "Не удалось показать обложку",
        move |_| archive::preview_cover(&payload.source),
    )
    .await
}

#[tauri::command]
async fn set_cover(payload: CoverChoice) -> Result<Entry, String> {
    archive_operation(
        "Не удалось сохранить обложку",
        move |root| {
            archive::set_cover(
                root,
                &payload.slug,
                payload.preset.as_deref(),
                payload.source.as_deref(),
            )
        },
    )
    .await
}

#[derive(Deserialize)]
struct Launch {
    slug: String,
    launcher: String,
    eula: bool,
    download: bool,
}

type Process = std::sync::Arc<std::sync::Mutex<Option<console::Server>>>;

#[tauri::command]
async fn open_working_folder(payload: Slug) -> Result<(), String> {
    archive_operation("Не удалось открыть рабочую папку", move |root| {
        let path = archive::working_copy_path(root, &payload.slug)?;
        tauri_plugin_opener::open_path(path, None::<&str>)?;
        Ok(())
    })
    .await
}

#[tauri::command]
async fn inspect_launch(payload: Slug) -> Result<launch::LaunchInfo, String> {
    archive_operation(
        "Не удалось подготовить запуск",
        move |root| launch::inspect(root, &payload.slug),
    )
    .await
}

#[tauri::command]
async fn launch_server(payload: Launch, state: tauri::State<'_, Process>) -> Result<(), String> {
    let process = state.inner().clone();
    archive_operation(
        "Не удалось запустить сервер",
        move |root| {
            let mut current = process
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Идёт запуск"))?;
            anyhow::ensure!(current.is_none(), "Сервер уже запущен");
            let (child, log) = launch::start_with_log(
                root,
                &payload.slug,
                &payload.launcher,
                payload.eula,
                payload.download,
            )?;
            *current = Some(console::Server::new(
                child,
                log,
                payload.slug,
                &payload.launcher,
            ));
            Ok(())
        },
    )
    .await
}

#[tauri::command(async)]
fn server_snapshot(state: tauri::State<'_, Process>) -> Result<Option<console::Snapshot>, String> {
    let mut current = state.try_lock().map_err(|_| "Идёт запуск")?;
    let Some(server) = current.as_mut() else {
        return Ok(None);
    };
    let snapshot = server.snapshot().map_err(|e| e.to_string())?;
    if !snapshot.running {
        *current = None;
    }
    Ok(Some(snapshot))
}

#[tauri::command]
fn send_command(command: String, state: tauri::State<'_, Process>) -> Result<(), String> {
    state
        .try_lock()
        .map_err(|_| "Сервер занят")?
        .as_mut()
        .ok_or("Сервер не запущен")?
        .send(&command)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_server(payload: Slug, state: tauri::State<'_, Process>) -> Result<(), String> {
    let process = state.inner().clone();
    archive_operation(
        "Не удалось удалить сервер",
        move |root| {
            let current = process
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Сервер занят"))?;
            anyhow::ensure!(
                !current
                    .as_ref()
                    .is_some_and(|server| server.slug() == payload.slug),
                "Сначала остановите сервер"
            );
            archive::delete_server(root, &payload.slug)
        },
    )
    .await
}

#[tauri::command]
async fn read_server_log(payload: Slug) -> Result<String, String> {
    archive_operation(
        "Не удалось прочитать журнал",
        move |root| launch::read_log(root, &payload.slug),
    )
    .await
}

#[tauri::command]
fn stop_server(state: tauri::State<'_, Process>, force: Option<bool>) -> Result<(), String> {
    if force != Some(true) {
        return send_command("stop".into(), state);
    }
    state
        .try_lock()
        .map_err(|_| "Сервер занят")?
        .as_mut()
        .ok_or("Сервер не запущен")?
        .force_stop()
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_plugins(
    catalog: plugin_catalog::Catalog,
    name: String,
) -> Result<Vec<plugin_catalog::Project>, String> {
    tauri::async_runtime::spawn_blocking(move || plugin_catalog::search(catalog, &name))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Не удалось найти плагин: {e}"))
}

pub fn run() {
    let process = Process::default();
    tauri::Builder::default()
        .manage(process.clone())
        .on_window_event(move |_, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if process.try_lock().map_or(true, |current| current.is_some()) {
                    api.prevent_close();
                }
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            inspect_launch,
            open_working_folder,
            launch_server,
            server_snapshot,
            send_command,
            stop_server,
            read_server_log,
            delete_server,
            list_servers,
            get_server,
            search_plugins,
            import_server,
            save_server,
            set_favorite,
            add_screenshot,
            read_screenshot,
            preview_cover,
            set_cover,
        ])
        .run(tauri::generate_context!())
        .expect("Не удалось запустить Worldshelf");
}
