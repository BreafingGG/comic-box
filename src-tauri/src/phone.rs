//! What Android needs beyond the desktop app: permission to read the comics folder, a list of folders to
//! pick from, comics opened from other apps, and the system bars. On a computer these do nothing.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::{say, Answer};

#[derive(Serialize)]
pub struct Place {
    name: String,
    path: String,
}

#[derive(Serialize)]
pub struct Listing {
    folders: Vec<Place>,
    /// Comics directly in this folder.
    comics: usize,
}

#[cfg(target_os = "android")]
mod native {
    use serde::{de::DeserializeOwned, Deserialize, Serialize};
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    pub struct Phone(PluginHandle<Wry>);

    #[derive(Deserialize)]
    pub struct Value<T> {
        pub value: T,
    }

    pub fn init() -> TauriPlugin<Wry> {
        Builder::new("phone")
            .setup(|app, api| {
                app.manage(Phone(api.register_android_plugin("app.comicbox.reader", "PhonePlugin")?));
                Ok(())
            })
            .build()
    }

    pub fn call<T: DeserializeOwned>(app: &AppHandle, command: &str, args: impl Serialize) -> Result<T, String> {
        app.state::<Phone>().0.run_mobile_plugin(command, args).map_err(|e| e.to_string())
    }
}
#[cfg(target_os = "android")]
pub use native::init;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Answer<T> + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(say)?
}

/// Copies of comics that other apps handed to us, as paths.
pub fn opened(_app: &AppHandle) -> Answer<Vec<String>> {
    #[cfg(target_os = "android")]
    return native::call::<native::Value<Vec<String>>>(_app, "opened", ()).map(|v| v.value);
    #[cfg(not(target_os = "android"))]
    Ok(Vec::new())
}

/// Removing a book leaves the reader's own files alone, but a copy we made ourselves goes too.
pub fn forget_copy(_app: &AppHandle, _path: Option<String>) {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let Some(path) = _path.map(PathBuf::from) else { return };
        if _app.path().app_data_dir().is_ok_and(|d| path.starts_with(d.join("opened"))) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[tauri::command]
pub async fn storage_access(_app: AppHandle) -> Answer<bool> {
    #[cfg(target_os = "android")]
    return blocking(move || native::call::<native::Value<bool>>(&_app, "access", ()).map(|v| v.value)).await;
    #[cfg(not(target_os = "android"))]
    Ok(true)
}

/// Opens Android's own settings page for this permission.
#[tauri::command]
pub async fn ask_storage(_app: AppHandle) -> Answer<()> {
    #[cfg(target_os = "android")]
    blocking(move || native::call::<serde_json::Value>(&_app, "ask", ())).await?;
    Ok(())
}

/// The phone's own storage, then any memory cards.
#[tauri::command]
pub async fn storage_roots(_app: AppHandle) -> Answer<Vec<Place>> {
    #[cfg(target_os = "android")]
    return blocking(move || {
        let found = native::call::<native::Value<Vec<(String, String)>>>(&_app, "roots", ())?;
        Ok(found.value.into_iter().map(|(name, path)| Place { name, path }).collect())
    })
    .await;
    #[cfg(not(target_os = "android"))]
    Ok(Vec::new())
}

#[tauri::command]
pub async fn list_folder(path: PathBuf) -> Answer<Listing> {
    blocking(move || list(&path).map_err(|_| "That folder could not be opened.".to_owned())).await
}

fn list(path: &Path) -> std::io::Result<Listing> {
    let mut listing = Listing { folders: Vec::new(), comics: 0 };
    for entry in std::fs::read_dir(path)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            listing.folders.push(Place { name, path: path.to_string_lossy().into_owned() });
        } else if path.extension().is_some_and(|e| ["cbz", "cbr", "cb7"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
            listing.comics += 1;
        }
    }
    listing.folders.sort_by_key(|f| f.name.to_lowercase());
    Ok(listing)
}

/// Colours the space behind the status and navigation bars, and hides both while reading.
#[tauri::command]
pub async fn set_bars(_app: AppHandle, color: String, light: bool, hidden: bool) -> Answer<()> {
    #[cfg(target_os = "android")]
    blocking(move || {
        let args = serde_json::json!({ "color": color, "light": light, "hidden": hidden });
        native::call::<serde_json::Value>(&_app, "bars", args)
    })
    .await?;
    #[cfg(not(target_os = "android"))]
    let _ = (color, light, hidden);
    Ok(())
}
