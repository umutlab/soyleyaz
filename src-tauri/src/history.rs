//! The latest dictations, in memory only.

use serde::Serialize;
use std::collections::VecDeque;

pub const MAX_ENTRIES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub id: u64,
    pub text: String,
}

/// Never written to disk: it disappears when the app closes.
#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    next_id: u64,
}

impl History {
    pub fn push(&mut self, text: String) {
        self.next_id += 1;
        self.entries.push_front(Entry {
            id: self.next_id,
            text,
        });
        self.entries.truncate(MAX_ENTRIES);
    }

    /// Newest first.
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

    pub fn clear(&mut self) {
        self.entries.clear();
    }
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
        history.clear();
        assert!(history.entries().is_empty());
        assert_eq!(history.latest(), None);
    }
}
