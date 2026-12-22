mod phone;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use comicbox_engine::{Book, BookDetail, Engine, Library};
use comicbox_panels::Rect;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager, State};

type Shared = Arc<Engine>;
type Answer<T> = Result<T, String>;

/// Files the system asked us to open before the window was ready to hear about it.
#[derive(Default)]
struct Opened {
    waiting: Mutex<Option<Vec<String>>>,
}

fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// File work runs off the main thread so the window never freezes.
async fn work<T: Send + 'static>(
    engine: &State<'_, Shared>,
    f: impl FnOnce(&Engine) -> anyhow::Result<T> + Send + 'static,
) -> Answer<T> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || f(&engine)).await.map_err(say)?.map_err(say)
}

fn scan(app: &AppHandle, engine: &Engine) -> anyhow::Result<()> {
    let result = engine.scan(&|p| {
        let _ = app.emit("scan-progress", p);
    });
    let _ = app.emit("library-changed", ());
    result
}

#[tauri::command]
async fn get_library(engine: State<'_, Shared>) -> Answer<Library> {
    work(&engine, |e| Ok(e.library())).await
}
#[tauri::command]
async fn add_folder(app: AppHandle, engine: State<'_, Shared>, path: String) -> Answer<()> {
    work(&engine, move |e| {
        if !Path::new(&path).is_dir() {
            anyhow::bail!("Comic Box can only open comic files and folders.");
        }
        e.add_folder(Path::new(&path))?;
        scan(&app, e)
    })
    .await
}
#[tauri::command]
async fn remove_folder(engine: State<'_, Shared>, path: String) -> Answer<()> {
    work(&engine, move |e| e.remove_folder(&path)).await
}
#[tauri::command]
async fn add_files(engine: State<'_, Shared>, paths: Vec<PathBuf>) -> Answer<Vec<String>> {
    work(&engine, move |e| e.add_files(&paths)).await
}
#[tauri::command]
async fn remove_book(app: AppHandle, engine: State<'_, Shared>, id: String) -> Answer<()> {
    work(&engine, move |e| {
        let path = e.library().books.into_iter().find(|b| b.id == id).map(|b| b.path);
        e.remove_book(&id)?;
        phone::forget_copy(&app, path);
        Ok(())
    })
    .await
}
#[tauri::command]
async fn rescan(app: AppHandle, engine: State<'_, Shared>) -> Answer<()> {
    work(&engine, move |e| scan(&app, e)).await
}
#[tauri::command]
async fn open_book(engine: State<'_, Shared>, id: String) -> Answer<BookDetail> {
    work(&engine, move |e| e.open_book(&id)).await
}
#[tauri::command]
async fn save_progress(engine: State<'_, Shared>, id: String, page: u32) -> Answer<Book> {
    work(&engine, move |e| e.save_progress(&id, page)).await
}
#[tauri::command]
async fn set_finished(engine: State<'_, Shared>, id: String, finished: bool) -> Answer<Book> {
    work(&engine, move |e| e.set_finished(&id, finished)).await
}
#[tauri::command]
async fn toggle_bookmark(engine: State<'_, Shared>, id: String, page: u32) -> Answer<Book> {
    work(&engine, move |e| e.toggle_bookmark(&id, page)).await
}
#[tauri::command]
async fn get_panels(engine: State<'_, Shared>, id: String, page: u32, rtl: bool) -> Answer<Vec<Rect>> {
    work(&engine, move |e| Ok(comicbox_panels::detect(&e.page(&id, page)?.0, rtl))).await
}
#[tauri::command]
async fn log_reading(engine: State<'_, Shared>, date: String, seconds: u32) -> Answer<()> {
    work(&engine, move |e| e.log_reading(&date, seconds)).await
}
#[tauri::command]
async fn get_settings(engine: State<'_, Shared>) -> Answer<serde_json::Value> {
    work(&engine, |e| Ok(e.settings())).await
}
#[tauri::command]
async fn save_settings(engine: State<'_, Shared>, settings: serde_json::Value) -> Answer<()> {
    work(&engine, move |e| e.save_settings(settings)).await
}
/// The window asks once when it starts. Later files arrive as `open-files` events.
#[tauri::command]
async fn take_opened_files(app: AppHandle, opened: State<'_, Opened>) -> Answer<Vec<String>> {
    let mut files = opened.waiting.lock().unwrap().take().unwrap_or_default();
    files.extend(tauri::async_runtime::spawn_blocking(move || phone::opened(&app)).await.map_err(say)??);
    Ok(files)
}

fn open_files(app: &AppHandle, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    let state = app.state::<Opened>();
    let mut waiting = state.waiting.lock().unwrap();
    match waiting.as_mut() {
        Some(list) => list.extend(paths),
        None => {
            let _ = app.emit("open-files", paths);
        }
    }
}

fn files_in(args: impl Iterator<Item = String>, cwd: &Path) -> Vec<String> {
    args.skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| cwd.join(a))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// Answers `comic://…/page/<id>/<n>`, `thumb/<id>/<n>` and `cover/<id>`.
fn image(engine: &Engine, request: &Request<Vec<u8>>) -> Option<(Vec<u8>, &'static str)> {
    let path = percent_encoding::percent_decode_str(request.uri().path()).decode_utf8().ok()?;
    let mut parts = path.trim_start_matches('/').split('/');
    let (kind, id) = (parts.next()?, parts.next()?);
    let page = parts.next().and_then(|n| n.parse().ok());
    match kind {
        "page" => engine.page(id, page?).ok(),
        "thumb" => engine.thumb(id, page?).ok().map(|b| (b, "image/jpeg")),
        "cover" => engine.cover(id).ok().map(|b| (b, "image/jpeg")),
        _ => None,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(phone::init());
    #[cfg(not(target_os = "android"))]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            open_files(app, files_in(args.into_iter(), Path::new(&cwd)));
        }))
        .plugin(tauri_plugin_dialog::init());
    builder
        .manage(Opened { waiting: Mutex::new(Some(Vec::new())) })
        .register_asynchronous_uri_scheme_protocol("comic", |ctx, request, responder| {
            let engine = ctx.app_handle().state::<Shared>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let response = match image(&engine, &request) {
                    Some((bytes, mime)) => Response::builder()
                        .header(header::CONTENT_TYPE, mime)
                        .header(header::CACHE_CONTROL, "max-age=600")
                        .body(bytes),
                    None => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()),
                };
                responder.respond(response.expect("fixed headers are valid"));
            });
        })
        .setup(|app| {
            // Tests point this at an empty folder so they never touch a real library.
            let (data, cache) = match std::env::var_os("COMIC_BOX_DATA") {
                Some(dir) => (PathBuf::from(&dir), PathBuf::from(&dir).join("cache")),
                None => (app.path().app_data_dir()?, app.path().app_cache_dir()?),
            };
            let engine: Shared = Arc::new(Engine::open(&data, &cache)?);
            app.manage(engine.clone());
            let cwd = std::env::current_dir().unwrap_or_default();
            open_files(app.handle(), files_in(std::env::args(), &cwd));
            // Pick up comics added or moved since last time.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || scan(&handle, &engine));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_library, add_folder, remove_folder, add_files, remove_book, rescan, open_book, save_progress,
            set_finished, toggle_bookmark, get_panels, log_reading, get_settings, save_settings, take_opened_files,
            phone::storage_access, phone::ask_storage, phone::storage_roots, phone::list_folder, phone::set_bars
        ])
        .build(tauri::generate_context!())
        .expect("Comic Box could not start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let paths = urls.iter().filter_map(|u| u.to_file_path().ok()).map(|p| p.to_string_lossy().into_owned());
                open_files(_app, paths.collect());
            }
        });
}
