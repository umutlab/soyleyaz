//! Wires the core into a Tauri tray application.

mod autostart;
mod commands;
pub(crate) mod context;
mod engine;
mod files;
mod overlay;
mod runtime;
mod shortcuts;
mod tray;
mod updates;

use crate::config::{first_run_aware, Settings};
use crate::paths::resolve_paths;
use context::{Context, EngineMsg};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{App, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn webview_dir(context: &Context) -> PathBuf {
    context.paths.models_dir.with_file_name("webview")
}

fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn create_settings_window(app: &AppHandle, context: &Context) -> tauri::Result<()> {
    let mut builder =
        WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
            .title("SöyleYaz")
            .disable_drag_drop_handler()
            // F5 or Ctrl+R would throw away unsaved edits and file results.
            .browser_accelerator_keys(false)
            .inner_size(1050.0, 750.0)
            .min_inner_size(620.0, 480.0)
            .visible(false);
    if context.paths.portable {
        builder = builder.data_directory(webview_dir(context));
    }
    builder.build()?;
    Ok(())
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("executable has no folder")?;
    let paths = resolve_paths(exe_dir, &app.path().app_data_dir()?);
    let settings = first_run_aware(&paths.config_file, paths.portable);

    let (inputs, input_rx) = channel();
    let (engine_tx, engine_rx) = channel();
    let history = crate::history::History::open(paths.config_file.with_file_name("history.dat"));
    let context = Arc::new(Context {
        paths,
        settings: RwLock::new(settings.clone()),
        inputs,
        engine: engine_tx,
        history: Mutex::new(history),
        update: Mutex::default(),
        download: Mutex::new(None),
        notice_until: Mutex::new(None),
        idle: AtomicBool::new(true),
        paused: AtomicBool::new(false),
        processor: Mutex::new(""),
        pending_notice: Mutex::new(None),
    });
    app.manage(context.clone());
    let handle = app.handle().clone();

    create_settings_window(&handle, &context)?;
    overlay::create(&handle, &context)?;
    tray::create(&handle, context.clone())?;
    start_threads(&handle, &context, input_rx, engine_rx);
    updates::run_daily(handle.clone(), context.clone());
    register_shortcut(&handle, &context, &settings);
    let usable = context.usable();
    // Also repairs an entry that is missing, for example after setup was left
    // unfinished or an uninstall removed it. Task Manager's choice is respected.
    autostart::ensure(&handle, settings.autostart, usable, context.paths.portable);

    // At login a usable app stays in the tray instead of opening its window.
    let at_login = std::env::args().any(|a| a == autostart::FLAG);
    if !usable || !at_login {
        show_settings(&handle);
    }
    Ok(())
}

fn start_threads(
    app: &AppHandle,
    context: &Arc<Context>,
    inputs: std::sync::mpsc::Receiver<crate::state::Input>,
    messages: std::sync::mpsc::Receiver<EngineMsg>,
) {
    let (a, c) = (app.clone(), context.clone());
    std::thread::spawn(move || engine::run(a, c, messages));
    let (a, c) = (app.clone(), context.clone());
    std::thread::spawn(move || runtime::run(a, c, inputs));
    let _ = context.engine.send(EngineMsg::Reload);
}

fn register_shortcut(app: &AppHandle, context: &Arc<Context>, settings: &Settings) {
    if shortcuts::register(app, context, &settings.shortcut).is_err() {
        overlay::show_event(
            app,
            context,
            crate::controller::UiEvent::Notice(crate::controller::NoticeKind::ShortcutTaken),
        );
        *context::lock(&context.pending_notice) =
            Some(crate::controller::NoticeKind::ShortcutTaken);
        show_settings(app);
    }
}

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_settings(app)
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(commands::MicTest::default())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::copy_preview,
            commands::preview_record,
            files::file_chunk,
            crate::writing::writing_get,
            crate::writing::writing_save,
            crate::writing::writing_assist,
            commands::history_state,
            commands::set_history_mode,
            commands::edit_history,
            commands::delete_history,
            commands::favorite_history,
            commands::get_settings,
            commands::set_settings,
            commands::suspend_shortcut,
            commands::list_microphones,
            commands::model_status,
            commands::download_model,
            commands::cancel_download,
            commands::delete_model,
            commands::mic_test_start,
            commands::mic_test_stop,
            commands::app_info,
            commands::take_notice,
            commands::get_history,
            commands::copy_history,
            commands::clear_history,
            commands::get_update,
            commands::check_update,
            commands::open_update,
        ])
        .on_window_event(|window, event| {
            // Closing the settings window keeps the app in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                // The page is not told that it was hidden, so clean up here.
                commands::on_settings_hidden(window.app_handle());
                let _ = window.hide();
            }
            // Minimising does not tell the page either.
            if matches!(event, WindowEvent::Resized(_))
                && window.label() == "settings"
                && window.is_minimized().unwrap_or(false)
            {
                commands::on_settings_hidden(window.app_handle());
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to start Söyleyaz");
}
