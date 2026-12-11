//! Notification area icon and menu.

use super::context::{lock, Context};
use super::show_settings;
use crate::config::UiLanguage;
use crate::state::Input;
use arboard::SetExtWindows;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

const ID: &str = "main";

fn menu(app: &AppHandle, language: UiLanguage, paused: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let [pause, copy, settings, quit] = match language {
        UiLanguage::Tr => [
            "Dinlemeyi duraklat",
            "Son metni kopyala",
            "Ayarlar",
            "Çıkış",
        ],
        UiLanguage::En => ["Pause dictation", "Copy last text", "Settings", "Quit"],
    };
    let pause = CheckMenuItem::with_id(app, "pause", pause, true, paused, None::<&str>)?;
    let copy = MenuItem::with_id(app, "copy", copy, true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", settings, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    Menu::with_items(app, &[&pause, &copy, &settings, &quit])
}

pub fn create(app: &AppHandle, context: Arc<Context>) -> tauri::Result<()> {
    let language = context.settings().ui_language;
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("Söyleyaz")
        .menu(&menu(app, language, false)?)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "pause" => {
                let _ = context.inputs.send(Input::TogglePause);
            }
            "copy" => copy_last(&context),
            "settings" => show_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_settings(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Redraws the menu in the chosen language.
/// Also keeps the pause check mark equal to the real state.
pub fn relabel(app: &AppHandle, context: &Context) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(ID) {
        let paused = context.paused.load(Ordering::SeqCst);
        let language = context.settings().ui_language;
        tray.set_menu(Some(menu(app, language, paused)?))?;
    }
    Ok(())
}

fn copy_last(context: &Context) {
    let Some(text) = lock(&context.history).latest().map(str::to_owned) else {
        return;
    };
    let _ = copy(&text);
}

pub fn copy(text: &str) -> Result<(), arboard::Error> {
    // The user asked for this copy, so it may stay in local clipboard history,
    // but it must not be synced off this PC.
    arboard::Clipboard::new()?
        .set()
        .exclude_from_cloud()
        .text(text)
}
