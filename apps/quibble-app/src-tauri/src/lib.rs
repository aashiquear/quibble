//! Quibble app shell (Tauri 2): Windows, macOS, Linux, iOS and Android.
//!
//! The window content is the shared `ui/` folder. This file is deliberately thin
//! glue: every command forwards to `quibble-core` (pure logic) or
//! `quibble-native` (I/O), both of which are unit-tested without a GUI.
//!
//! Desktop adds the system-wide checker (`overlay.rs`): select text in any app,
//! press Ctrl/⌘+Shift+Q, and a small always-on-top pop-up offers fixes and rewrites.

use quibble_core::llm::HttpRequest;
use quibble_native::{GoogleToken, HttpResponse, Store};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(desktop)]
mod overlay;
#[cfg(desktop)]
mod watcher;

fn store(app: &AppHandle) -> Result<Store, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("store");
    Store::new(dir)
}

/// Everything the core can do, behind one command. See `quibble_core::rpc`.
#[tauri::command]
fn core_call(method: String, params: String) -> String {
    quibble_core::call(&method, &params)
}

/// HTTP from Rust, so AI servers and web pages are reachable without CORS trouble.
#[tauri::command]
async fn http_fetch(request: HttpRequest) -> Result<HttpResponse, String> {
    tauri::async_runtime::spawn_blocking(move || quibble_native::http(&request))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn kv_get(app: AppHandle, key: String) -> Result<Option<String>, String> {
    store(&app)?.get(&key)
}

#[tauri::command]
fn kv_set(app: AppHandle, key: String, value: String) -> Result<(), String> {
    store(&app)?.set(&key, &value)?;
    // let the other windows (notebook, overlay) follow settings changes; big notebook bodies are not broadcast
    if !key.starts_with("notebook:") {
        let _ = app.emit("kv-changed", json!({ "key": key, "value": value }));
    }
    Ok(())
}

#[tauri::command]
fn kv_delete(app: AppHandle, key: String) -> Result<(), String> {
    store(&app)?.delete(&key)
}

#[tauri::command]
fn system_info() -> Value {
    json!({ "ram_gb": quibble_native::memory_gb(), "os": std::env::consts::OS })
}

/// "Save to device". Desktop asks where; mobile writes into the app's documents folder.
#[tauri::command]
async fn save_file(
    app: AppHandle,
    name: String,
    contents: String,
) -> Result<Option<String>, String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;
        let Some(picked) = app
            .dialog()
            .file()
            .set_file_name(&name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        std::fs::write(&path, contents).map_err(|e| e.to_string())?;
        Ok(Some(path.to_string_lossy().to_string()))
    }
    #[cfg(mobile)]
    {
        let dir = app.path().document_dir().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = dir.join(safe);
        std::fs::write(&path, contents).map_err(|e| e.to_string())?;
        Ok(Some(path.to_string_lossy().to_string()))
    }
}

/// Google sign-in for Drive: opens the system browser and waits for the loopback redirect.
#[tauri::command]
async fn google_sign_in(
    app: AppHandle,
    client_id: String,
    client_secret: String,
) -> Result<GoogleToken, String> {
    tauri::async_runtime::spawn_blocking(move || {
        quibble_native::google_sign_in(&client_id, &client_secret, |url| {
            use tauri_plugin_opener::OpenerExt;
            let _ = app.opener().open_url(url, None::<&str>);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn google_refresh(
    client_id: String,
    client_secret: String,
    refresh_token: String,
) -> Result<GoogleToken, String> {
    tauri::async_runtime::spawn_blocking(move || {
        quibble_native::google_refresh(&client_id, &client_secret, &refresh_token)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Open the notebook in its own window (desktop). On phones the UI navigates in place instead.
#[tauri::command]
fn open_notebook(app: AppHandle, query: String) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if let Some(existing) = app.get_webview_window("notebook-1") {
            let _ = existing.set_focus();
            return Ok(());
        }
        let url = if query.is_empty() {
            "notebook.html".to_string()
        } else {
            format!("notebook.html?{query}")
        };
        tauri::WebviewWindowBuilder::new(&app, "notebook-1", tauri::WebviewUrl::App(url.into()))
            .title("Quibble Notebook")
            .inner_size(1240.0, 880.0)
            .min_inner_size(360.0, 480.0)
            .build()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(mobile)]
    {
        let _ = (app, query);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(desktop)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        core_call,
        http_fetch,
        kv_get,
        kv_set,
        kv_delete,
        system_info,
        save_file,
        google_sign_in,
        google_refresh,
        open_notebook,
        overlay::overlay_text,
        overlay::overlay_replace,
        overlay::overlay_alt,
        overlay::overlay_copied,
        overlay::overlay_close
    ]);
    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        core_call,
        http_fetch,
        kv_get,
        kv_set,
        kv_delete,
        system_info,
        save_file,
        google_sign_in,
        google_refresh,
        open_notebook
    ]);

    builder
        .setup(|app| {
            #[cfg(desktop)]
            overlay::setup(app)?;
            let _ = app; // (nothing to set up on mobile)
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Quibble");
}
