//! The small recording indicator. It must never take keyboard focus.

use super::context::{lock, notice_name, Context, NOTICE_SECONDS};
use crate::controller::UiEvent;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOWNOACTIVATE};

pub const LABEL: &str = "overlay";
const WIDTH: f64 = 450.0;
const HEIGHT: f64 = 64.0;
const BOTTOM_MARGIN: f64 = 72.0;

pub fn create(app: &AppHandle, context: &Context) -> tauri::Result<()> {
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Söyleyaz")
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false);
    if context.paths.portable {
        builder = builder.data_directory(super::webview_dir(context));
    }
    builder.build()?.set_ignore_cursor_events(true)
}

fn place(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    // Follow the mouse so the indicator is on the screen being used.
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let x = area.position.x + ((f64::from(area.size.width) - WIDTH * scale) / 2.0) as i32;
        let bottom = area.position.y + area.size.height as i32;
        let y = bottom - ((HEIGHT + BOTTOM_MARGIN) * scale) as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

/// Failures here only affect the indicator, so they are not propagated.
pub fn show_event(app: &AppHandle, context: &Context, event: UiEvent) {
    let _ = app.emit("ui-language", context.settings().ui_language);
    match event {
        UiEvent::Notice(kind) => {
            *lock(&context.notice_until) =
                Some(Instant::now() + Duration::from_secs(NOTICE_SECONDS));
            let _ = app.emit("notice", notice_name(kind));
        }
        other => {
            if other == UiEvent::Listening {
                // A new recording replaces an older notice.
                *lock(&context.notice_until) = None;
            }
            context.idle.store(
                matches!(other, UiEvent::Idle | UiEvent::Paused),
                Ordering::SeqCst,
            );
            let _ = app.emit("ui-state", other);
        }
    }
    if matches!(
        event,
        UiEvent::Listening | UiEvent::Transcribing | UiEvent::Notice(_)
    ) {
        place(app);
        set_visible(app, true);
    } else {
        hide_when_done(app, context);
    }
}

fn notice_active(until: Option<Instant>, now: Instant) -> bool {
    until.is_some_and(|until| now < until)
}

pub fn showing_notice(context: &Context) -> bool {
    notice_active(*lock(&context.notice_until), Instant::now())
}

pub fn hide_when_done(app: &AppHandle, context: &Context) {
    if showing_notice(context) || !context.idle.load(Ordering::SeqCst) {
        return;
    }
    set_visible(app, false);
}

/// Tauri's `show` may activate the window and move focus away from the text
/// field being dictated into, so Win32 is called with an explicit no-activate.
fn set_visible(app: &AppHandle, visible: bool) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let Ok(handle) = window.hwnd() else {
        return;
    };
    let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
    // SAFETY: the handle belongs to a window this app keeps alive.
    let _ = unsafe { ShowWindowAsync(HWND(handle.0), command) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_stops_being_on_screen_when_its_time_is_up() {
        let now = Instant::now();
        assert!(notice_active(Some(now + Duration::from_secs(1)), now));
        assert!(!notice_active(Some(now), now));
        assert!(!notice_active(None, now));
    }
}
