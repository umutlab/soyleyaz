//! Puts the transcribed text into the focused window.

pub mod win;

use anyhow::Result;
use std::time::Duration;

const MODIFIER_POLL: Duration = Duration::from_millis(20);
const MODIFIER_POLLS: u32 = 100; // 2 seconds
const RESTORE_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipContent {
    Empty,
    Text(String),
    /// Images, files, rich text: anything that cannot be restored faithfully.
    Other,
}

pub trait Desktop {
    fn clipboard(&mut self) -> Result<ClipContent>;
    /// Sets text that stays out of clipboard history and cloud sync.
    fn set_clipboard_private(&mut self, text: &str) -> Result<()>;
    fn clear_clipboard(&mut self) -> Result<()>;
    fn paste(&mut self) -> Result<()>;
    fn type_text(&mut self, text: &str) -> Result<()>;
    fn modifiers_down(&mut self) -> bool;
    fn target_is_elevated(&mut self) -> bool;
    fn sleep(&mut self, duration: Duration);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Inserted,
    LeftOnClipboard,
}

pub fn inject(desktop: &mut impl Desktop, text: &str) -> Result<Outcome> {
    if text.is_empty() {
        return Ok(Outcome::Inserted);
    }
    // Windows silently drops input sent to a window running as administrator,
    // and a held Ctrl/Shift would turn Ctrl+V into another shortcut.
    if desktop.target_is_elevated() || !wait_for_modifiers(desktop) {
        desktop.set_clipboard_private(text)?;
        return Ok(Outcome::LeftOnClipboard);
    }
    match desktop.clipboard() {
        Ok(ClipContent::Other) | Err(_) => {
            desktop.type_text(text)?;
            Ok(Outcome::Inserted)
        }
        Ok(previous) => paste_and_restore(desktop, text, previous),
    }
}

fn wait_for_modifiers(desktop: &mut impl Desktop) -> bool {
    for _ in 0..MODIFIER_POLLS {
        if !desktop.modifiers_down() {
            return true;
        }
        desktop.sleep(MODIFIER_POLL);
    }
    false
}

fn paste_and_restore(
    desktop: &mut impl Desktop,
    text: &str,
    previous: ClipContent,
) -> Result<Outcome> {
    desktop.set_clipboard_private(text)?;
    if desktop.paste().is_err() {
        return Ok(Outcome::LeftOnClipboard);
    }
    // The target reads the clipboard asynchronously.
    desktop.sleep(RESTORE_DELAY);
    // The text is already inserted; a failed restore must not report failure.
    let _ = match previous {
        ClipContent::Text(old) => desktop.set_clipboard_private(&old),
        _ => desktop.clear_clipboard(),
    };
    Ok(Outcome::Inserted)
}

#[cfg(test)]
mod tests;
