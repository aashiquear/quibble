//! Live "check as you type in any app" — the extension point, not yet an implementation.
//!
//! The selection shortcut in `overlay.rs` works everywhere today. Watching the
//! focused text field of *another* application continuously (and drawing
//! underlines over it) has to go through each operating system's accessibility
//! API, and each needs user-granted permission:
//!
//! | OS      | API                                   | Read focused text                         | Text bounds for underlines            |
//! |---------|---------------------------------------|-------------------------------------------|----------------------------------------|
//! | macOS   | AXUIElement (ApplicationServices)     | `AXFocusedUIElement` → `AXValue`          | `AXBoundsForRange`                     |
//! | Windows | UI Automation (`windows` crate)       | `IUIAutomationTextPattern::DocumentRange` | `IUIAutomationTextRange::GetBoundingRectangles` |
//! | Linux   | AT-SPI 2 over D-Bus (`atspi` crate)   | `Text::get_text`                          | `Text::get_range_extents` (X11; Wayland varies) |
//!
//! To add a platform: implement [`TextWatcher`] for it, return it from
//! [`platform_watcher`], and the loop in [`start`] does the rest — it already
//! runs the same `quibble_core::check` used everywhere else and emits a
//! `watcher-issues` event that an overlay window can draw from.

use quibble_core::check::{check, CheckOptions, Issue};
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Screen rectangle in physical pixels.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a platform backend must provide.
pub trait TextWatcher: Send {
    /// Has the user granted the accessibility permission this backend needs?
    fn permitted(&self) -> bool;
    /// Text of the focused editable element in the frontmost app, or `None` when
    /// nothing editable is focused or the field is a password/secure field.
    fn focused_text(&mut self) -> Option<String>;
    /// Screen rectangle of a UTF-16 range of that text (for drawing an underline).
    fn bounds(&mut self, start: usize, end: usize) -> Option<Rect>;
}

#[derive(Serialize, Clone)]
struct Report {
    issues: Vec<Issue>,
    rects: Vec<Option<Rect>>,
}

/// Returns the backend for this OS once one exists.
fn platform_watcher() -> Option<Box<dyn TextWatcher>> {
    // #[cfg(target_os = "macos")]   { return Some(Box::new(macos::AxWatcher::new())); }
    // #[cfg(target_os = "windows")] { return Some(Box::new(windows::UiaWatcher::new())); }
    // #[cfg(target_os = "linux")]   { return Some(Box::new(linux::AtspiWatcher::new())); }
    None
}

pub fn start(app: &AppHandle) {
    let Some(mut watcher) = platform_watcher() else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            std::thread::sleep(Duration::from_millis(700));
            if !watcher.permitted() {
                continue;
            }
            let Some(text) = watcher.focused_text() else {
                continue;
            };
            if text == last || text.len() > 30_000 {
                continue;
            }
            last = text.clone();
            let issues = check(
                &text,
                &CheckOptions {
                    no_suggestions: true,
                    ..Default::default()
                },
            );
            let rects = issues
                .iter()
                .map(|i| watcher.bounds(i.start, i.end))
                .collect();
            let _ = app.emit("watcher-issues", Report { issues, rects });
        }
    });
}
