//! "Start with Windows", for the current user only.

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use tauri::AppHandle;
use windows_registry::CURRENT_USER;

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

/// Where Task Manager and Settings > Apps > Startup record the user's choice.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Windows marks a disabled entry with an odd first byte (`03`), an enabled one
/// with an even byte (`02`, `06`). A missing value means "not disabled".
fn disabled_flag(value: &[u8]) -> bool {
    value.first().is_some_and(|b| b & 1 == 1)
}

fn disabled_by_user(app: &AppHandle) -> bool {
    CURRENT_USER
        .open(APPROVED)
        .and_then(|key| key.get_value(&app.package_info().name))
        .is_ok_and(|value| disabled_flag(&value))
}

/// Whether the login entry should exist now. A portable copy only refreshes an
/// entry it already owns: creating one would take over the installed copy's
/// entry with a path that disappears once the USB drive is removed.
fn wanted(setting: bool, usable: bool, disabled_by_user: bool, portable_new: bool) -> bool {
    setting && usable && !disabled_by_user && !portable_new
}

/// Writes or refreshes the login entry once the app can actually dictate:
/// setup was finished or a speech model is installed. Finishing setup is
/// optional, so it alone must not decide. A choice made in Task Manager wins.
pub fn ensure(app: &AppHandle, setting: bool, usable: bool, portable: bool) {
    let portable_new = portable && !entry(app).is_some_and(|e| e.is_enabled().unwrap_or(false));
    if wanted(setting, usable, disabled_by_user(app), portable_new) {
        sync(app, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_manager_choice_is_read_from_the_approved_value() {
        assert!(!disabled_flag(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(disabled_flag(&[3, 0, 0, 0, 0x10, 0x20, 0, 0, 0, 0, 0, 0]));
        assert!(!disabled_flag(&[6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!disabled_flag(&[]));
    }

    #[test]
    fn entry_is_written_once_usable_and_never_against_the_user() {
        assert!(wanted(true, true, false, false));
        assert!(!wanted(true, false, false, false));
        assert!(!wanted(true, true, true, false));
        assert!(!wanted(false, true, false, false));
        assert!(!wanted(true, true, false, true));
    }
}
