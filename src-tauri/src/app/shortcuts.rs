//! Global hotkeys.

use super::context::Context;
use crate::state::Input;
use std::sync::Arc;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const ESCAPE: &str = "Escape";

pub fn register(
    app: &AppHandle,
    context: &Arc<Context>,
    shortcut: &str,
) -> Result<(), tauri_plugin_global_shortcut::Error> {
    let context = context.clone();
    app.global_shortcut()
        .on_shortcut(shortcut, move |_, _, event| {
            let input = match event.state {
                ShortcutState::Pressed => Input::KeyDown,
                ShortcutState::Released => Input::KeyUp,
            };
            let _ = context.inputs.send(input);
        })
}

pub fn unregister(app: &AppHandle, shortcut: &str) {
    // Already unregistered is fine.
    let _ = app.global_shortcut().unregister(shortcut);
}

/// Escape belongs to other programs except while recording.
pub fn grab_escape(app: &AppHandle, context: &Arc<Context>, grab: bool) {
    if !grab {
        unregister(app, ESCAPE);
        return;
    }
    let context = context.clone();
    // If another program owns Escape, recording still works without cancel.
    let _ = app
        .global_shortcut()
        .on_shortcut(ESCAPE, move |_, _, event| {
            if event.state == ShortcutState::Pressed {
                let _ = context.inputs.send(Input::Cancel);
            }
        });
}
