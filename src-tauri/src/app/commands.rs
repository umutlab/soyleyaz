//! Calls available to the settings window.

use super::context::{lock, Context, EngineMsg};
use super::{runtime, shortcuts, sync_autostart, tray};
use crate::audio::capture::{list_microphones as microphones, Recording};
use crate::config::{save_settings, ModelId, Settings};
use crate::models::catalog::{spec, vad_spec};
use crate::models::download::{download, verify};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

type Shared<'a> = State<'a, Arc<Context>>;
const SETTINGS_WINDOW: &str = "settings";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct MicTest(Mutex<Option<Recording>>);

#[tauri::command]
pub fn get_settings(context: Shared) -> Settings {
    context.settings()
}

/// Returns an error code the UI translates. Nothing changes if the shortcut fails.
#[tauri::command]
pub fn set_settings(app: AppHandle, context: Shared, settings: Settings) -> Result<(), String> {
    let old = context.settings();
    if settings.shortcut != old.shortcut {
        shortcuts::unregister(&app, &old.shortcut);
        if shortcuts::register(&app, &context, &settings.shortcut).is_err() {
            let _ = shortcuts::register(&app, &context, &old.shortcut);
            return Err("shortcut-taken".into());
        }
    }
    save_settings(&context.paths.config_file, &settings).map_err(|_| "save-failed")?;
    context.replace_settings(settings.clone());
    if settings.autostart != old.autostart {
        sync_autostart(&app, settings.autostart);
    }
    if settings.ui_language != old.ui_language {
        let _ = tray::relabel(&app, settings.ui_language);
    }
    if settings.model != old.model {
        let _ = context.engine.send(EngineMsg::Reload);
    }
    Ok(())
}

/// Lets the settings window read the keys of the current shortcut while rebinding.
#[tauri::command]
pub fn suspend_shortcut(app: AppHandle, context: Shared, suspend: bool) {
    let shortcut = context.settings().shortcut;
    shortcuts::unregister(&app, &shortcut);
    if !suspend {
        let _ = shortcuts::register(&app, &context, &shortcut);
    }
}

#[tauri::command]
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

#[tauri::command]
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
    let _ = lock(&test.0).take().map(Recording::stop);
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    portable: bool,
}

#[tauri::command]
pub fn app_info(context: Shared) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        portable: context.paths.portable,
    }
}
