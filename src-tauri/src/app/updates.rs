//! Looks for newer releases in the background.

use super::context::{lock, Context};
use super::overlay;
use crate::controller::{NoticeKind, UiEvent};
use crate::update;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Late enough for the windows to be listening.
const FIRST_CHECK: Duration = Duration::from_secs(15);
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Stores what was found; announces each new version once.
fn check(app: &AppHandle, context: &Context) -> &'static str {
    let Ok(found) = update::check() else {
        return "failed";
    };
    let Some(release) = found else {
        return "latest";
    };
    let known = lock(&context.update).replace(release.clone());
    let _ = app.emit_to("settings", "update-changed", ());
    if known.is_none_or(|old| old.version != release.version) {
        overlay::show_event(app, context, UiEvent::Notice(NoticeKind::UpdateAvailable));
    }
    "found"
}

/// For the button in settings; the answer arrives as an event.
pub fn check_now(app: AppHandle, context: Arc<Context>) {
    std::thread::spawn(move || {
        let result = check(&app, &context);
        let _ = app.emit_to("settings", "update-checked", result);
    });
}

pub fn run_daily(app: AppHandle, context: Arc<Context>) {
    if !update::valid_repository(update::REPOSITORY) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if context.settings().check_updates {
                check(&app, &context);
            }
            std::thread::sleep(INTERVAL);
        }
    });
}
