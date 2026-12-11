//! The user's own words, given to Whisper as a hint so it spells them right.

/// Whisper only reads about 224 tokens of hint; Turkish averages ~3 characters each.
pub const MAX_PROMPT_CHARS: usize = 600;

/// One word or phrase per line or comma. `None` when there is nothing to say.
pub fn prompt(dictionary: &str) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    // Room for the closing full stop.
    let mut length = 1;
    for part in dictionary.split([',', ';', '\n']) {
        let word: String = part.chars().filter(|c| !c.is_control()).collect();
        let word = word.trim().to_owned();
        if word.is_empty() || words.contains(&word) {
            continue;
        }
        length += word.chars().count() + 2;
        if length > MAX_PROMPT_CHARS {
            break;
        }
        words.push(word);
    }
    (!words.is_empty()).then(|| format!("{}.", words.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_from_lines_and_commas() {
        assert_eq!(
            prompt("  Deniz \nTauri, whisper.cpp;; Deniz\n\n").as_deref(),
            Some("Deniz, Tauri, whisper.cpp.")
        );
    }

    #[test]
    fn nothing_useful_gives_no_hint() {
        assert_eq!(prompt(" ,\n; "), None);
    }

    #[test]
    fn control_characters_never_reach_native_code() {
        assert_eq!(prompt("a\0b\tc").as_deref(), Some("abc."));
    }

    #[test]
    fn stays_within_the_model_prompt_budget() {
        let many: Vec<String> = (0..500).map(|i| format!("kelime{i}")).collect();
        let hint = prompt(&many.join("\n")).unwrap();
        assert!(hint.chars().count() <= MAX_PROMPT_CHARS);
        assert!(hint.starts_with("kelime0, kelime1,"));
    }
}
