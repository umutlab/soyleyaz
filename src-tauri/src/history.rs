//! Dictation history is session-only until the user chooses Windows encryption.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_ENTRIES: usize = 100;
/// The archive is refused above this size on load, so it is never written larger.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const OFF: &[u8] = b"off";
const SAVE_ERROR: &str = "history-save-failed";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Session,
    Off,
    Encrypted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub text: String,
    pub favorite: bool,
    pub created: u64,
}

#[derive(Default, Clone, Serialize)]
pub struct History {
    entries: VecDeque<Entry>,
    mode: Mode,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    next_id: u64,
    // Never overwrite an unreadable archive, e.g. on a different Windows account.
    locked: bool,
    unsaved: bool,
}

impl History {
    pub fn open(path: PathBuf) -> Self {
        let mut history = Self {
            path: Some(path.clone()),
            ..Self::default()
        };
        // 100 entries never come close; a larger file is not ours.
        match crate::paths::read_capped(&path, MAX_FILE_BYTES) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(bytes) if bytes == OFF => history.mode = Mode::Off,
            Ok(bytes) => {
                let entries = crypt(bytes, false)
                    .ok()
                    .and_then(|data| serde_json::from_slice::<VecDeque<Entry>>(&data).ok());
                if let Some(entries) = entries {
                    history.mode = Mode::Encrypted;
                    history.entries = entries;
                    history.entries.truncate(MAX_ENTRIES);
                    history.next_id = history.entries.front().map_or(0, |entry| entry.id);
                } else {
                    history.locked = true;
                }
            }
            Err(_) => history.locked = true,
        }
        history
    }

    fn persist(&self) -> io::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return if self.mode == Mode::Session {
                Ok(())
            } else {
                Err(io::Error::other(SAVE_ERROR))
            };
        };
        match self.mode {
            Mode::Session => {
                remove(&path.with_extension("dat.tmp"))?;
                remove(path)
            }
            Mode::Off => replace(path, OFF),
            Mode::Encrypted => {
                let data = crypt(serde_json::to_vec(&self.entries)?, true)?;
                if data.len() as u64 > MAX_FILE_BYTES {
                    return Err(io::Error::other(SAVE_ERROR));
                }
                replace(path, &data)
            }
        }
    }

    // Only publish a user edit after it has also succeeded on disk.
    fn commit(&mut self, mut next: Self) -> Result<(), &'static str> {
        if self.mode != next.mode || next.mode == Mode::Encrypted || self.locked {
            next.persist().map_err(|_| SAVE_ERROR)?;
        }
        next.unsaved = false;
        *self = next;
        Ok(())
    }

    pub fn set_mode(&mut self, mode: Mode) -> Result<(), &'static str> {
        if self.locked {
            return Err("history-locked");
        }
        let mut next = self.clone();
        next.mode = mode;
        if mode == Mode::Off {
            next.entries.clear();
        }
        self.commit(next)
    }

    pub fn push(&mut self, text: String) {
        if self.mode == Mode::Off || self.locked || text.trim().is_empty() {
            return;
        }
        self.next_id += 1;
        self.entries.push_front(Entry {
            id: self.next_id,
            text,
            favorite: false,
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        });
        if self.entries.len() > MAX_ENTRIES {
            // Keep the newest dictation available even if every older item was starred.
            let index = self.entries.iter().rposition(|entry| !entry.favorite);
            self.entries
                .remove(index.filter(|&i| i > 0).unwrap_or(MAX_ENTRIES));
        }
        self.unsaved = self.mode == Mode::Encrypted && self.persist().is_err();
    }

    pub fn edit(&mut self, id: u64, text: String) -> Result<(), &'static str> {
        if text.trim().is_empty() || text.len() > 256 * 1024 {
            return Err("history-invalid");
        }
        let mut next = self.clone();
        next.entry_mut(id)?.text = text;
        self.commit(next)
    }

    fn entry_mut(&mut self, id: u64) -> Result<&mut Entry, &'static str> {
        self.entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or("history-missing")
    }

    pub fn favorite(&mut self, id: u64, favorite: bool) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.entry_mut(id)?.favorite = favorite;
        self.commit(next)
    }

    pub fn delete(&mut self, id: u64) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.entry_mut(id)?;
        next.entries.retain(|entry| entry.id != id);
        self.commit(next)
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.iter().cloned().collect()
    }

    pub fn get(&self, id: u64) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.text.as_str())
    }

    pub fn latest(&self) -> Option<&str> {
        self.entries.front().map(|e| e.text.as_str())
    }

    pub fn clear(&mut self) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.entries.clear();
        next.locked = false;
        self.commit(next)
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("dat.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

#[cfg(windows)]
fn crypt(mut data: Vec<u8>, encrypt: bool) -> io::Result<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(io::Error::other)?,
        pbData: data.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: input lives through the synchronous call. DPAPI owns the output
    // allocation until we copy it and free it exactly once with LocalFree.
    unsafe {
        if encrypt {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, flags, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, flags, &mut out)
        }
        .map_err(|_| io::Error::other(SAVE_ERROR))?;
        if out.pbData.is_null() {
            return Err(io::Error::other(SAVE_ERROR));
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(not(windows))]
fn crypt(_: Vec<u8>, _: bool) -> io::Result<Vec<u8>> {
    Err(io::Error::other("DPAPI unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_bounded() {
        let mut history = History::default();
        for i in 0..MAX_ENTRIES + 3 {
            history.push(format!("metin {i}"));
        }
        let entries = history.entries();
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].text, format!("metin {}", MAX_ENTRIES + 2));
        assert_eq!(history.latest(), Some(entries[0].text.as_str()));
    }

    #[test]
    fn ids_stay_valid_when_newer_text_arrives() {
        let mut history = History::default();
        history.push("ilk".into());
        let id = history.entries()[0].id;
        history.push("ikinci".into());
        assert_eq!(history.get(id), Some("ilk"));
    }

    #[test]
    fn clear_forgets_everything() {
        let mut history = History::default();
        history.push("gizli".into());
        history.clear().unwrap();
        assert!(history.entries().is_empty());
        assert_eq!(history.latest(), None);
    }

    #[test]
    fn edit_favorite_and_delete_use_stable_ids() {
        let mut history = History::default();
        history.push("ilk".into());
        history.favorite(1, true).unwrap();
        for i in 0..MAX_ENTRIES {
            history.push(i.to_string());
        }
        assert!(history.edit(1, "  ".into()).is_err());
        history.edit(1, "düzenlendi".into()).unwrap();
        assert_eq!(history.get(1), Some("düzenlendi"));
        assert_eq!(history.get(2), None);
        history.delete(1).unwrap();
        assert_eq!(history.get(1), None);
    }

    #[test]
    fn session_never_writes_and_off_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.dat");
        let mut history = History::open(path.clone());
        history.push("gizli".into());
        assert!(!path.exists());
        history.set_mode(Mode::Off).unwrap();
        assert!(history.latest().is_none());
        let mut history = History::open(path.clone());
        history.push("ignored".into());
        assert!(history.latest().is_none());
        assert_eq!(fs::read(&path).unwrap(), OFF);
        history.set_mode(Mode::Session).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn unreadable_archive_is_only_removed_on_explicit_clear() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.dat");
        fs::write(&path, b"invalid").unwrap();
        let mut history = History::open(path.clone());
        assert!(history.locked);
        history.push("ignored".into());
        assert!(history.set_mode(Mode::Off).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
        history.clear().unwrap();
        assert!(!path.exists());
    }

    #[cfg(windows)]
    #[test]
    fn an_archive_too_large_to_reopen_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.dat");
        let mut history = History::open(path.clone());
        history.set_mode(Mode::Encrypted).unwrap();
        history.push("kept".into());
        history.push("x".repeat(MAX_FILE_BYTES as usize));
        assert!(history.unsaved);
        assert_eq!(History::open(path).latest(), Some("kept"));
    }

    #[cfg(windows)]
    #[test]
    fn encrypted_round_trip_and_removal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.dat");
        let mut history = History::open(path.clone());
        history.push("private dictation".into());
        history.set_mode(Mode::Encrypted).unwrap();
        history.favorite(1, true).unwrap();
        assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("private dictation"));
        let mut restored = History::open(path.clone());
        assert_eq!(restored.entries(), history.entries());
        restored.clear().unwrap();
        assert!(History::open(path.clone()).entries().is_empty());
        restored.set_mode(Mode::Session).unwrap();
        assert!(!path.exists());
    }
}
