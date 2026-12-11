//! "Start with Windows", for the current user only.

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use tauri::AppHandle;

pub const FLAG: &str = "--autostart";

/// The library's default writes the entry for every account on the PC when the
/// app happens to run as administrator, although the executable sits in a folder
/// one user can change. So the mode is always set to the current user.
fn entry(app: &AppHandle) -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    AutoLaunchBuilder::new()
        .set_app_name(&app.package_info().name)
        .set_app_path(exe.to_str()?)
        .set_args(&[FLAG])
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
        .ok()
}

pub fn is_enabled(app: &AppHandle) -> bool {
    entry(app).is_some_and(|entry| entry.is_enabled().unwrap_or(false))
}

pub fn sync(app: &AppHandle, enabled: bool) {
    // A development build must not register itself to run at login.
    if cfg!(debug_assertions) {
        return;
    }
    if let Some(entry) = entry(app) {
        // Failing to register must not stop the app.
        let _ = if enabled {
            entry.enable()
        } else {
            entry.disable()
        };
    }
}
