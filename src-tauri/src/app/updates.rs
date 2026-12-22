//! Looks for newer releases in the background.

use super::context::{lock, Context};
use super::overlay;
use crate::controller::{NoticeKind, UiEvent};
use crate::update;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter};

/// Late enough for the windows to be listening.
const FIRST_CHECK: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_secs(60);
const QUIET_POLL: Duration = Duration::from_secs(2);

/// Dictation and its messages come first.
fn announce(app: &AppHandle, context: &Context) {
    while !context.idle.load(Ordering::SeqCst) || overlay::showing_notice(context) {
        std::thread::sleep(QUIET_POLL);
    }
    overlay::show_event(app, context, UiEvent::Notice(NoticeKind::UpdateAvailable));
}

/// Stores what was found and announces each new version once.
fn check(app: &AppHandle, context: &Context) -> &'static str {
    let Ok(found) = update::check() else {
        return "failed";
    };
    let new_version = {
        let mut known = lock(&context.update);
        let is_new = found
            .as_ref()
            .is_some_and(|f| known.as_ref().is_none_or(|k| k.version != f.version));
        // A withdrawn release disappears here too.
        known.clone_from(&found);
        is_new
    };
    let _ = app.emit_to("settings", "update-changed", ());
    if new_version {
        announce(app, context);
    }
    if found.is_some() {
        "found"
    } else {
        "latest"
    }
}

/// For the button in settings; the answer arrives as an event.
pub fn check_now(app: AppHandle, context: Arc<Context>) {
    std::thread::spawn(move || {
        let result = check(&app, &context);
        let _ = app.emit_to("settings", "update-checked", result);
    });
}

pub fn run_daily(app: AppHandle, context: Arc<Context>) {
    if !update::configured() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        // Wall-clock time, so hours spent asleep count.
        let mut attempt: Option<SystemTime> = None;
        let mut failures = 0;
        loop {
            let settings = context.settings();
            let since = attempt.map(|at| at.elapsed().unwrap_or_default());
            // Nothing is asked before the app is set up well enough to dictate.
            if context.usable() && settings.check_updates && update::due(since, failures) {
                attempt = Some(SystemTime::now());
                failures = match check(&app, &context) {
                    "failed" => failures + 1,
                    _ => 0,
                };
            }
            std::thread::sleep(TICK);
        }
    });
}
