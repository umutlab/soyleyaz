//! Calls available to the settings window.

use super::context::{lock, notice_name, Context, EngineMsg};
use super::{autostart, runtime, shortcuts, tray, updates};
use crate::audio::capture::{list_microphones as microphones, Recording};
use crate::config::{save_settings, valid_shortcut, ModelId, Settings, MAX_DICTIONARY_BYTES};
use crate::history::Entry;
use crate::models::catalog::{spec, vad_spec};
use crate::models::download::{download, verify};
use crate::state::Input;
use crate::update::{self, Release};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

type Shared<'a> = State<'a, Arc<Context>>;
const SETTINGS_WINDOW: &str = "settings";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[tauri::command]
pub fn copy_preview(text: String) -> Result<(), &'static str> {
    if text.is_empty() || text.len() > 512 * 1024 {
        return Err("copy-failed");
    }
    tray::copy(&text).map_err(|_| "copy-failed")
}

#[tauri::command]
pub fn preview_record(context: Shared, cancel: bool) -> Result<(), String> {
    context
        .inputs
        .send(if cancel {
            Input::Cancel
        } else {
            Input::Preview
        })
        .map_err(|_| "no-microphone".into())
}

#[derive(Default)]
pub struct MicTest(Mutex<Option<Recording>>);

#[tauri::command]
pub fn get_settings(context: Shared) -> Settings {
    context.settings()
}

/// Returns an error code the UI translates. Nothing changes if the shortcut fails.
#[tauri::command]
pub fn set_settings(app: AppHandle, context: Shared, settings: Settings) -> Result<(), String> {
    if settings.dictionary.len() > MAX_DICTIONARY_BYTES {
        return Err("dictionary-too-long".into());
    }
    let old = context.settings();
    let was_usable = context.usable();
    let rebind = settings.shortcut != old.shortcut;
    if rebind {
        if !valid_shortcut(&settings.shortcut) {
            return Err("shortcut-taken".into());
        }
        shortcuts::unregister(&app, &old.shortcut);
        if shortcuts::register(&app, &context, &settings.shortcut).is_err() {
            let _ = shortcuts::register(&app, &context, &old.shortcut);
            return Err("shortcut-taken".into());
        }
        // The old key's release may never arrive.
        let _ = context.inputs.send(Input::KeyUp);
    }
    if save_settings(&context.paths.config_file, &settings).is_err() {
        if rebind {
            shortcuts::unregister(&app, &settings.shortcut);
            let _ = shortcuts::register(&app, &context, &old.shortcut);
        }
        return Err("save-failed".into());
    }
    context.replace_settings(settings.clone());
    // The switch is an explicit choice and applies at once. Otherwise the entry
    // is written as soon as the app can dictate.
    if settings.autostart != old.autostart {
        autostart::sync(&app, settings.autostart);
    } else if !was_usable && context.usable() {
        autostart::ensure(&app, settings.autostart, true, context.paths.portable);
    }
    if settings.ui_language != old.ui_language {
        let _ = tray::relabel(&app, &context);
    }
    if settings.model != old.model {
        let _ = context.engine.send(EngineMsg::Reload);
    }
    Ok(())
}

/// Closes the microphone and restores the shortcut when the window goes away.
pub fn on_settings_hidden(app: &AppHandle) {
    // Dropping it closes the microphone without converting audio nobody needs.
    drop(lock(&app.state::<MicTest>().0).take());
    if let Some(context) = app.try_state::<Arc<Context>>() {
        resume_shortcut(app, &context);
        let _ = context.inputs.send(Input::HidePreview);
    }
    let _ = app.emit_to(SETTINGS_WINDOW, "settings-hidden", ());
}

fn resume_shortcut(app: &AppHandle, context: &Arc<Context>) {
    let shortcut = context.settings().shortcut;
    shortcuts::unregister(app, &shortcut);
    let _ = shortcuts::register(app, context, &shortcut);
    let _ = context.inputs.send(Input::KeyUp);
}

#[tauri::command]
pub fn get_history(context: Shared) -> Vec<Entry> {
    lock(&context.history).entries()
}

#[tauri::command]
pub fn copy_history(context: Shared, id: u64) -> Result<(), String> {
    let text = lock(&context.history).get(id).map(str::to_owned);
    let text = text.ok_or("copy-failed")?;
    tray::copy(&text).map_err(|_| "copy-failed".into())
}

#[tauri::command]
pub fn clear_history(context: Shared) -> Result<(), &'static str> {
    lock(&context.history).clear()
}

#[tauri::command]
pub fn history_state(context: Shared) -> crate::history::History {
    lock(&context.history).clone()
}

#[tauri::command]
pub fn set_history_mode(context: Shared, mode: crate::history::Mode) -> Result<(), &'static str> {
    lock(&context.history).set_mode(mode)
}

#[tauri::command]
pub fn edit_history(context: Shared, id: u64, text: String) -> Result<(), &'static str> {
    lock(&context.history).edit(id, text)
}

#[tauri::command]
pub fn delete_history(context: Shared, id: u64) -> Result<(), &'static str> {
    lock(&context.history).delete(id)
}

#[tauri::command]
pub fn favorite_history(context: Shared, id: u64, favorite: bool) -> Result<(), &'static str> {
    lock(&context.history).favorite(id, favorite)
}

#[derive(Serialize)]
pub struct UpdateStatus {
    /// `false` in a build that was not told where releases are published.
    configured: bool,
    release: Option<Release>,
}

#[tauri::command]
pub fn get_update(context: Shared) -> UpdateStatus {
    UpdateStatus {
        configured: update::configured(),
        release: lock(&context.update).clone(),
    }
}

#[tauri::command]
pub fn check_update(app: AppHandle, context: Shared) {
    updates::check_now(app, context.inner().clone());
}

#[tauri::command]
pub fn open_update(context: Shared) -> Result<(), String> {
    let release = lock(&context.update).clone().ok_or("update-open-failed")?;
    update::open_page(&release).map_err(|_| "update-open-failed".into())
}

#[tauri::command]
pub fn take_notice(context: Shared) -> Option<String> {
    lock(&context.pending_notice).take().map(notice_name)
}

/// Lets the settings window read the keys of the current shortcut while rebinding.
#[tauri::command]
pub fn suspend_shortcut(app: AppHandle, context: Shared, suspend: bool) {
    if suspend {
        shortcuts::unregister(&app, &context.settings().shortcut);
    } else {
        resume_shortcut(&app, &context);
    }
}

// Off the main thread: a slow audio driver must not freeze the window.
#[tauri::command(async)]
pub fn list_microphones() -> Vec<String> {
    microphones()
}

#[derive(Serialize)]
pub struct ModelStatus {
    id: ModelId,
    bytes: u64,
    downloaded: bool,
}

#[tauri::command]
pub fn model_status(context: Shared) -> Vec<ModelStatus> {
    [ModelId::LargeV3Turbo, ModelId::Small]
        .into_iter()
        .map(|id| ModelStatus {
            id,
            bytes: spec(id).bytes,
            downloaded: context.downloaded(id),
        })
        .collect()
}

fn fetch(app: &AppHandle, context: &Context, id: ModelId, cancel: &AtomicBool) -> bool {
    let dir = &context.paths.models_dir;
    let last = Mutex::new(Instant::now());
    let progress = |done: u64, total: u64| {
        let mut last = lock(&last);
        if done == total || last.elapsed() >= PROGRESS_INTERVAL {
            *last = Instant::now();
            let _ = app.emit_to(SETTINGS_WINDOW, "download-progress", (done, total));
        }
    };
    [vad_spec(), spec(id)].into_iter().all(|model| {
        verify(&dir.join(model.file), model).is_ok()
            || download(model, dir, cancel, progress).is_ok()
    })
}

#[tauri::command]
pub fn download_model(app: AppHandle, context: Shared, id: ModelId) -> Result<(), String> {
    let mut running = lock(&context.download);
    if running.is_some() {
        return Err("download-running".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *running = Some(cancel.clone());
    let context = context.inner().clone();
    std::thread::spawn(move || {
        let ok = fetch(&app, &context, id, &cancel);
        *lock(&context.download) = None;
        if ok {
            let _ = context.engine.send(EngineMsg::Reload);
            // The app can dictate now; start it with Windows as the setting says.
            autostart::ensure(
                &app,
                context.settings().autostart,
                context.model_ready(),
                context.paths.portable,
            );
        }
        let cancelled = cancel.load(Ordering::SeqCst);
        let _ = app.emit_to(SETTINGS_WINDOW, "download-done", (ok, cancelled));
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_download(context: Shared) {
    if let Some(cancel) = lock(&context.download).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
pub fn delete_model(context: Shared, id: ModelId) -> Result<(), String> {
    let path = context.paths.models_dir.join(spec(id).file);
    std::fs::remove_file(path).map_err(|_| "delete-failed")?;
    let _ = context.engine.send(EngineMsg::Reload);
    Ok(())
}

#[tauri::command(async)]
pub fn mic_test_start(app: AppHandle, context: Shared, test: State<MicTest>) -> Result<(), String> {
    let device = context.settings().microphone;
    let recording = runtime::record_with_levels(&app, device.as_deref(), SETTINGS_WINDOW)
        .map_err(|_| "no-microphone")?;
    *lock(&test.0) = Some(recording);
    Ok(())
}

#[tauri::command]
pub fn mic_test_stop(test: State<MicTest>) {
    // The audio is discarded.
    drop(lock(&test.0).take());
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    portable: bool,
    /// Events sent before the page was listening are caught up with these.
    paused: bool,
    processor: &'static str,
}

#[tauri::command]
pub fn app_info(context: Shared) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        portable: context.paths.portable,
        paused: context.paused.load(Ordering::SeqCst),
        processor: *lock(&context.processor),
    }
}
