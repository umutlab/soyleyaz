//! Win32 implementation of [`Desktop`].

use super::{ClipContent, Desktop};
use anyhow::{ensure, Context, Result};
use arboard::{Clipboard, SetExtWindows};
use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EnumClipboardFormats, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_NULL,
};

const RESPOND_TIMEOUT_MS: u32 = 1_000;

// CF_TEXT, CF_OEMTEXT, CF_UNICODETEXT, CF_LOCALE
const PLAIN_TEXT_FORMATS: [u32; 4] = [1, 7, 13, 16];

/// Formats arboard adds to keep text out of history and cloud sync.
const PRIVACY_FORMATS: [PCWSTR; 2] = [
    w!("CanIncludeInClipboardHistory"),
    w!("CanUploadToCloudClipboard"),
];

fn privacy_format_ids() -> [u32; 2] {
    // SAFETY: both names are static NUL-terminated strings.
    PRIVACY_FORMATS.map(|name| unsafe { RegisterClipboardFormatW(name) })
}

/// Whether restoring only the text would lose nothing.
fn is_plain_text(formats: &[u32], private_ids: &[u32]) -> bool {
    formats
        .iter()
        .all(|f| PLAIN_TEXT_FORMATS.contains(f) || private_ids.contains(f))
}

#[derive(Default)]
pub struct WinDesktop;

fn open_clipboard() -> Result<Clipboard> {
    Clipboard::new().context("the clipboard is unavailable")
}

fn clipboard_formats() -> Result<Vec<u32>> {
    // SAFETY: the clipboard is closed again on every path after a successful open.
    unsafe {
        OpenClipboard(None).context("the clipboard is busy")?;
        let mut formats = Vec::new();
        let mut format = EnumClipboardFormats(0);
        while format != 0 {
            formats.push(format);
            format = EnumClipboardFormats(format);
        }
        let _ = CloseClipboard();
        Ok(formats)
    }
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    // SAFETY: `inputs` is a valid slice and the size matches the element type.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    ensure!(
        sent as usize == inputs.len(),
        "Windows blocked the keystrokes"
    );
    Ok(())
}

fn token_is_elevated(process: HANDLE) -> windows::core::Result<bool> {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0u32;
    // SAFETY: out pointers reference live locals of the declared size; the token is closed.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        let queried = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        queried?;
    }
    Ok(elevation.TokenIsElevated != 0)
}

fn foreground_is_elevated() -> bool {
    let mut pid = 0u32;
    // SAFETY: `pid` outlives the call; the process handle is closed.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        // Access denied on the token also means a higher integrity level.
        let target = token_is_elevated(process).unwrap_or(true);
        let _ = CloseHandle(process);
        target && !token_is_elevated(GetCurrentProcess()).unwrap_or(false)
    }
}

impl Desktop for WinDesktop {
    fn clipboard(&mut self) -> Result<ClipContent> {
        let formats = clipboard_formats()?;
        if formats.is_empty() {
            return Ok(ClipContent::Empty);
        }
        if !is_plain_text(&formats, &privacy_format_ids()) {
            return Ok(ClipContent::Other);
        }
        Ok(ClipContent::Text(open_clipboard()?.get_text()?))
    }

    fn set_clipboard_private(&mut self, text: &str) -> Result<()> {
        open_clipboard()?
            .set()
            .exclude_from_history()
            .exclude_from_cloud()
            .text(text)
            .context("could not write to the clipboard")
    }

    fn clear_clipboard(&mut self) -> Result<()> {
        open_clipboard()?
            .clear()
            .context("could not clear the clipboard")
    }

    fn paste(&mut self) -> Result<()> {
        let down = KEYBD_EVENT_FLAGS(0);
        send(&[
            key(VK_CONTROL, 0, down),
            key(VK_V, 0, down),
            key(VK_V, 0, KEYEVENTF_KEYUP),
            key(VK_CONTROL, 0, KEYEVENTF_KEYUP),
        ])
    }

    fn type_text(&mut self, text: &str) -> Result<()> {
        let none = VIRTUAL_KEY(0);
        // Many programs ignore a Unicode line feed, so a real key is used. With
        // Shift, chat programs start a new line instead of sending the message.
        let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
        let inputs: Vec<INPUT> = normalised
            .encode_utf16()
            .flat_map(|unit| {
                if unit == u16::from(b'\n') {
                    vec![
                        key(VK_SHIFT, 0, KEYBD_EVENT_FLAGS(0)),
                        key(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
                        key(VK_RETURN, 0, KEYEVENTF_KEYUP),
                        key(VK_SHIFT, 0, KEYEVENTF_KEYUP),
                    ]
                } else {
                    vec![
                        key(none, unit, KEYEVENTF_UNICODE),
                        key(none, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                    ]
                }
            })
            .collect();
        send(&inputs)
    }

    fn modifiers_down(&mut self) -> bool {
        [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            // SAFETY: takes a plain key code; the high bit means "down".
            .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
    }

    fn target_is_elevated(&mut self) -> bool {
        foreground_is_elevated()
    }

    fn clipboard_version(&mut self) -> u32 {
        // SAFETY: takes no arguments and only reads a counter.
        unsafe { GetClipboardSequenceNumber() }
    }

    fn target_responds(&mut self) -> bool {
        // SAFETY: WM_NULL carries no data and the call gives up after the timeout.
        unsafe {
            let window = GetForegroundWindow();
            SendMessageTimeoutW(
                window,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                RESPOND_TIMEOUT_MS,
                None,
            )
            .0 != 0
        }
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_history_markers_still_count_as_plain_text() {
        let ours = [50_000, 50_001];
        assert!(is_plain_text(&[13, 50_000, 16, 50_001, 1], &ours));
        assert!(!is_plain_text(&[13, 8], &ours), "a bitmap is not text");
    }
}
