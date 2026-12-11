//! The user's own words, given to Whisper as a hint so it spells them right.

/// Whisper only reads about 224 tokens of hint; Turkish averages ~3 characters each.
pub const MAX_PROMPT_CHARS: usize = 500;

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
        let longer = length + word.chars().count() + 2;
        if longer > MAX_PROMPT_CHARS {
            continue;
        }
        length = longer;
        words.push(word);
    }
    (!words.is_empty()).then(|| format!("{}.", words.join(", ")))
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// On noise Whisper tends to repeat its hint. Two or more words that appear in
/// the hint in the same order are worth a second look.
pub fn is_echo(text: &str, hint: &str) -> bool {
    let (said, hinted) = (words(text), words(hint));
    said.len() >= 2 && hinted.windows(said.len()).any(|w| w == said.as_slice())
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

    #[test]
    fn one_oversized_line_does_not_discard_the_rest() {
        let long = "x".repeat(MAX_PROMPT_CHARS);
        assert_eq!(prompt(&format!("{long}\nTauri")).as_deref(), Some("Tauri."));
    }

    #[test]
    fn output_repeating_the_hint_is_suspect() {
        let hint = "Deniz, Tauri, whisper.cpp.";
        assert!(is_echo("Deniz, Tauri, whisper.cpp.", hint));
        assert!(is_echo("tauri whisper.cpp", hint));
        assert!(!is_echo("Tauri.", hint), "one word is ordinary speech");
        assert!(!is_echo("Deniz bugün Tauri öğreniyor.", hint));
        assert!(!is_echo("", hint));
    }
}
