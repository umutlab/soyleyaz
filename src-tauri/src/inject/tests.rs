use super::*;

#[derive(Default)]
struct Fake {
    clip: Option<ClipContent>,
    log: Vec<String>,
    modifier_polls_left: u32,
    elevated: bool,
    paste_fails: bool,
    set_fails: bool,
    copied_while_waiting: bool,
    copied_while_pasting: bool,
    hung: bool,
    version: u32,
}

impl Desktop for Fake {
    fn clipboard(&mut self) -> Result<ClipContent> {
        self.clip.clone().ok_or_else(|| anyhow::anyhow!("locked"))
    }
    fn set_clipboard_private(&mut self, text: &str) -> Result<()> {
        anyhow::ensure!(!self.set_fails, "locked");
        self.clip = Some(ClipContent::Text(text.into()));
        self.log.push(format!("set {text}"));
        Ok(())
    }
    fn clear_clipboard(&mut self) -> Result<()> {
        self.clip = Some(ClipContent::Empty);
        self.log.push("clear".into());
        Ok(())
    }
    fn paste(&mut self) -> Result<()> {
        if self.copied_while_pasting {
            self.version += 1;
        }
        anyhow::ensure!(!self.paste_fails, "blocked");
        self.log.push("paste".into());
        Ok(())
    }
    fn type_text(&mut self, text: &str) -> Result<()> {
        self.log.push(format!("type {text}"));
        Ok(())
    }
    fn modifiers_down(&mut self) -> bool {
        let down = self.modifier_polls_left > 0;
        self.modifier_polls_left = self.modifier_polls_left.saturating_sub(1);
        down
    }
    fn target_is_elevated(&mut self) -> bool {
        self.elevated
    }
    fn target_responds(&mut self) -> bool {
        !self.hung
    }
    fn clipboard_version(&mut self) -> u32 {
        self.version
    }
    fn sleep(&mut self, _: Duration) {
        if self.copied_while_waiting {
            self.version += 1;
        }
    }
}

fn with_clip(clip: ClipContent) -> Fake {
    Fake {
        clip: Some(clip),
        ..Fake::default()
    }
}

#[test]
fn text_is_pasted_and_old_clipboard_restored() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::Inserted);
    assert_eq!(d.log, ["set new", "paste", "set old"]);
}

#[test]
fn empty_clipboard_is_cleared_after() {
    let mut d = with_clip(ClipContent::Empty);
    inject(&mut d, "new").unwrap();
    assert_eq!(d.log, ["set new", "paste", "clear"]);
}

#[test]
fn non_text_clipboard_is_untouched_and_text_typed() {
    let mut d = with_clip(ClipContent::Other);
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::Inserted);
    assert_eq!(d.log, ["type new"]);
}

#[test]
fn unreadable_clipboard_is_untouched_and_text_typed() {
    let mut d = Fake::default();
    inject(&mut d, "new").unwrap();
    assert_eq!(d.log, ["type new"]);
}

#[test]
fn a_clipboard_that_cannot_be_written_falls_back_to_typing() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    d.set_fails = true;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::Inserted);
    assert_eq!(d.log, ["type new"]);
    assert_eq!(d.clip, Some(ClipContent::Text("old".into())));
}

#[test]
fn waits_for_modifiers_before_paste() {
    let mut d = with_clip(ClipContent::Empty);
    d.modifier_polls_left = 5;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::Inserted);
    assert_eq!(d.modifier_polls_left, 0);
}

#[test]
fn modifiers_stuck_over_2s_leaves_text_on_clipboard() {
    let mut d = with_clip(ClipContent::Empty);
    d.modifier_polls_left = 1_000;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::LeftOnClipboard);
    assert_eq!(d.log, ["set new"]);
}

#[test]
fn elevated_target_leaves_text_on_clipboard() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    d.elevated = true;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::LeftOnClipboard);
    assert_eq!(d.log, ["set new"]);
}

#[test]
fn elevated_target_with_busy_clipboard_still_gets_the_text() {
    let mut d = Fake {
        elevated: true,
        ..Fake::default()
    };
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::LeftOnClipboard);
    assert_eq!(d.log, ["set new"]);
}

#[test]
fn empty_text_does_nothing() {
    let mut d = with_clip(ClipContent::Empty);
    assert_eq!(inject(&mut d, "").unwrap(), Outcome::Inserted);
    assert!(d.log.is_empty());
}

#[test]
fn paste_error_keeps_text_on_clipboard() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    d.paste_fails = true;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::LeftOnClipboard);
    assert_eq!(d.clip, Some(ClipContent::Text("new".into())));
}

#[test]
fn non_text_clipboard_survives_copy_only_paths() {
    let mut d = with_clip(ClipContent::Other);
    d.elevated = true;
    assert_eq!(inject(&mut d, "new").unwrap(), Outcome::Withheld);
    assert!(d.log.is_empty());
}

#[test]
fn something_copied_during_the_paste_is_not_overwritten() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    d.copied_while_waiting = true;
    inject(&mut d, "new").unwrap();
    assert_eq!(d.log, ["set new", "paste"]);
}

#[test]
fn a_hung_target_keeps_the_dictation_on_the_clipboard() {
    let mut d = with_clip(ClipContent::Text("secret".into()));
    d.hung = true;
    inject(&mut d, "new").unwrap();
    assert_eq!(d.log, ["set new", "paste"]);
}

#[test]
fn a_copy_made_before_the_paste_returns_is_not_overwritten() {
    let mut d = with_clip(ClipContent::Text("old".into()));
    d.copied_while_pasting = true;
    inject(&mut d, "new").unwrap();
    assert_eq!(d.log, ["set new", "paste"]);
}
