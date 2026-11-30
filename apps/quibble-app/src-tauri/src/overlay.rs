//! The system-wide checker (desktop only).
//!
//! How it works today — the *selection* path, which behaves the same on Windows,
//! macOS and Linux and needs no per-app integration:
//!
//!   1. You select text in any application and press Ctrl+Shift+Q (⌘+Shift+Q on macOS).
//!   2. Quibble sends that app a "copy" keystroke and reads the clipboard. On Linux it
//!      can also read the highlighted text (primary selection) directly. On Wayland,
//!      where synthetic keystrokes do not reach other apps, it reads the highlighted
//!      text — or, for apps that do not publish one, whatever you copied with Ctrl+C —
//!      just after the pop-up takes focus, and "Replace" copies the new text for you
//!      to paste.
//!   3. A small, always-on-top, semi-transparent pop-up (`ui/overlay.html`) shows
//!      the issues, a corrected version and tone rewrites.
//!   4. "Replace" puts the new text on the clipboard and sends "paste" back.
//!
//! Your previous clipboard contents are restored afterwards.
//!
//! Underlining text *live inside other apps as you type* needs each platform's
//! accessibility API; that is scaffolded in `watcher.rs` and tracked in docs/ROADMAP.md.

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
pub struct OverlayState {
    /// The text captured from the other app.
    text: Mutex<String>,
    /// What was on the clipboard before we borrowed it.
    saved_clipboard: Mutex<Option<String>>,
    /// The other candidate (copied vs highlighted text) the pop-up can switch to.
    alt: Mutex<Option<AltText>>,
    /// What the highlight and the clipboard held last time, to tell which one is new.
    last_primary: Mutex<String>,
    last_clipboard: Mutex<String>,
}

#[derive(Clone, serde::Serialize)]
pub struct AltText {
    /// "clipboard" or "selection"
    kind: &'static str,
    text: String,
}

#[cfg(target_os = "macos")]
const MOD_KEY: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const MOD_KEY: Key = Key::Control;

fn chord(letter: char) -> Result<(), String> {
    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|e| format!("Quibble could not send keystrokes: {e}"))?;
    enigo
        .key(MOD_KEY, Direction::Press)
        .map_err(|e| e.to_string())?;
    let result = enigo
        .key(Key::Unicode(letter), Direction::Click)
        .map_err(|e| e.to_string());
    // always release the modifier, even if the letter failed
    enigo
        .key(MOD_KEY, Direction::Release)
        .map_err(|e| e.to_string())?;
    result
}

/// True in a Wayland session, where keystrokes Quibble synthesises do not reach other apps.
fn wayland_session() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland"))
}

/// Linux keeps whatever text is highlighted in a "primary selection" that can be read
/// directly, with no copy keystroke. GTK must be used from the main thread.
#[cfg(target_os = "linux")]
mod linux {
    use gtk::gdk;
    use std::sync::mpsc;
    use std::time::Duration;
    use tauri::AppHandle;

    /// The highlighted text, or an empty string. On Wayland the compositor only hands
    /// this to the focused app, so read it once one of Quibble's windows has focus.
    pub fn primary_selection(app: &AppHandle) -> String {
        read(app, false)
    }

    /// The copied text (Ctrl+C), or an empty string. Same focus rule on Wayland.
    pub fn clipboard(app: &AppHandle) -> String {
        read(app, true)
    }

    fn read(app: &AppHandle, clipboard: bool) -> String {
        let (tx, rx) = mpsc::channel();
        let queued = app.run_on_main_thread(move || {
            let which = if clipboard {
                gdk::SELECTION_CLIPBOARD
            } else {
                gdk::SELECTION_PRIMARY
            };
            gtk::Clipboard::get(&which).request_text(move |_, text| {
                let _ = tx.send(text.map(|t| t.to_string()).unwrap_or_default());
            });
        });
        if queued.is_err() {
            return String::new();
        }
        rx.recv_timeout(Duration::from_millis(400))
            .unwrap_or_default()
    }

    pub fn set_clipboard(app: &AppHandle, text: String) {
        let _ = app.run_on_main_thread(move || {
            let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
            clipboard.set_text(&text);
            clipboard.store();
        });
    }
}

/// Copy the current selection of the frontmost app and return it.
fn capture_selection(state: &OverlayState) -> Result<String, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let before = clipboard.get_text().ok();
    // A sentinel tells us whether the copy actually produced something.
    let sentinel = "\u{2063}quibble\u{2063}";
    let _ = clipboard.set_text(sentinel);
    // The shortcut's own modifier keys are still held down; give the user a moment to let go.
    std::thread::sleep(Duration::from_millis(180));
    chord('c')?;
    let mut text = String::new();
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(40));
        if let Ok(t) = clipboard.get_text() {
            if t != sentinel {
                text = t;
                break;
            }
        }
    }
    *state.saved_clipboard.lock().unwrap() = before.clone();
    if text.is_empty() {
        // nothing was selected: put the clipboard back straight away
        if let Some(b) = before {
            let _ = clipboard.set_text(b);
        }
    }
    Ok(text)
}

fn restore_clipboard(state: &OverlayState) {
    if let Some(before) = state.saved_clipboard.lock().unwrap().take() {
        if let Ok(mut c) = arboard::Clipboard::new() {
            let _ = c.set_text(before);
        }
    }
}

fn show_overlay(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<OverlayState>();
    *state.alt.lock().unwrap() = None;
    #[allow(unused_mut)]
    let mut text = String::new();
    if !wayland_session() {
        text = capture_selection(&state)?;
        // an app that ignored the copy keystroke may still expose its highlighted text
        #[cfg(target_os = "linux")]
        if text.trim().is_empty() {
            text = linux::primary_selection(app);
        }
    }
    *state.text.lock().unwrap() = text.clone();

    let window = match app.get_webview_window("overlay") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(
            app,
            "overlay",
            tauri::WebviewUrl::App("overlay.html".into()),
        )
        .title("Quibble")
        .inner_size(420.0, 460.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?,
    };
    // Put the pop-up beside the mouse pointer, which is where the selection usually is.
    if let Ok(pos) = app.cursor_position() {
        let _ = window.set_position(tauri::PhysicalPosition::new(pos.x + 12.0, pos.y + 18.0));
    }
    let _ = window.show();
    let _ = window.set_focus();
    // Wayland: Quibble cannot send a copy keystroke, and the highlighted and copied text
    // only become readable once the pop-up has focus. Not every app publishes its
    // highlighted text, so the clipboard (the user pressing Ctrl+C first) is the fallback.
    #[cfg(target_os = "linux")]
    if wayland_session() {
        let (mut primary, mut copied) = (String::new(), String::new());
        for _ in 0..16 {
            std::thread::sleep(Duration::from_millis(75));
            if !window.is_focused().unwrap_or(false) {
                continue;
            }
            primary = linux::primary_selection(app);
            copied = linux::clipboard(app);
            if !primary.trim().is_empty() || !copied.trim().is_empty() {
                break;
            }
        }
        let mut last_primary = state.last_primary.lock().unwrap();
        let mut last_copied = state.last_clipboard.lock().unwrap();
        let primary_new = !primary.trim().is_empty() && primary != *last_primary;
        let copied_new = !copied.trim().is_empty() && copied != *last_copied;
        // Prefer whichever changed since the last check; the highlight wins a tie.
        let use_copied = !primary_new && (copied_new || primary.trim().is_empty());
        let (chosen, other, other_kind) = if use_copied {
            (copied.clone(), primary.clone(), "selection")
        } else {
            (primary.clone(), copied.clone(), "clipboard")
        };
        if !other.trim().is_empty() && other != chosen {
            *state.alt.lock().unwrap() = Some(AltText {
                kind: other_kind,
                text: other,
            });
        }
        *last_primary = primary;
        *last_copied = copied;
        text = chosen;
        *state.text.lock().unwrap() = text.clone();
    }
    let _ = window.emit("overlay-text", text);
    Ok(())
}

/// The overlay page asks for the text when it (re)loads.
#[tauri::command]
pub fn overlay_text(app: AppHandle) -> String {
    app.state::<OverlayState>().text.lock().unwrap().clone()
}

/// The other candidate text (Wayland only): what was copied if the pop-up shows the
/// highlighted text, or the other way round.
#[tauri::command]
pub fn overlay_alt(app: AppHandle) -> Option<AltText> {
    app.state::<OverlayState>().alt.lock().unwrap().clone()
}

/// The pop-up put `text` on the clipboard itself; do not mistake it for a new copy next time.
#[tauri::command]
pub fn overlay_copied(app: AppHandle, text: String) {
    *app.state::<OverlayState>().last_clipboard.lock().unwrap() = text;
}

/// Paste `text` over the selection in the app the user came from. Returns `false` when
/// Quibble could only put the text on the clipboard (Wayland) and the user must paste it.
#[tauri::command]
pub async fn overlay_replace(app: AppHandle, text: String) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        linux::set_clipboard(&app, text.clone());
        *app.state::<OverlayState>().last_clipboard.lock().unwrap() = text.clone();
        if wayland_session() {
            return Ok(false);
        }
    }
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide(); // focus returns to the previous app
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<OverlayState>();
        std::thread::sleep(Duration::from_millis(220));
        #[cfg(not(target_os = "linux"))]
        arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(text))
            .map_err(|e| e.to_string())?;
        chord('v')?;
        std::thread::sleep(Duration::from_millis(250));
        restore_clipboard(&state);
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn overlay_close(app: AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
    restore_clipboard(&app.state::<OverlayState>());
}

fn trigger(app: &AppHandle) {
    let app = app.clone();
    // off the event thread: capturing the selection sleeps while it waits for the clipboard
    std::thread::spawn(move || {
        if let Err(e) = show_overlay(&app) {
            eprintln!("quibble overlay: {e}");
        }
    });
}

pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(OverlayState::default());

    // ── global shortcut: Ctrl/⌘ + Shift + Q
    #[cfg(target_os = "macos")]
    let modifiers = Modifiers::SUPER | Modifiers::SHIFT;
    #[cfg(not(target_os = "macos"))]
    let modifiers = Modifiers::CONTROL | Modifiers::SHIFT;
    let shortcut = Shortcut::new(Some(modifiers), Code::KeyQ);
    app.handle().plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    trigger(app);
                }
            })
            .build(),
    )?;
    if let Err(e) = app.global_shortcut().register(shortcut) {
        eprintln!(
            "quibble: could not register the global shortcut ({e}); use the tray menu instead"
        );
    }

    // ── tray icon
    let open = MenuItem::with_id(app, "open", "Open Quibble", true, None::<&str>)?;
    let notebook = MenuItem::with_id(app, "notebook", "Notebook", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Check selected text", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &notebook, &check, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Quibble")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "notebook" => {
                let _ = crate::open_notebook(app.clone(), String::new());
            }
            "check" => trigger(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    crate::watcher::start(app.handle());
    Ok(())
}
