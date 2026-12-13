use super::*;
use crate::inject::ClipContent;
use std::time::Duration;

#[derive(Default)]
struct Mic {
    fail: bool,
    lost: bool,
}

impl Recorder for Mic {
    fn start(&mut self) -> Result<()> {
        anyhow::ensure!(!self.fail, "no microphone");
        Ok(())
    }
    fn lost(&self) -> bool {
        self.lost
    }
    fn stop(&mut self) -> Captured {
        Captured {
            pcm: vec![0.5; 10],
            device_lost: self.lost,
        }
    }
}

#[derive(Default)]
struct App {
    events: Vec<UiEvent>,
    jobs: Vec<Vec<f32>>,
    escape: bool,
    model_missing: bool,
}

impl Host for App {
    fn grab_escape(&mut self, grab: bool) {
        self.escape = grab;
    }
    fn emit(&mut self, event: UiEvent) {
        self.events.push(event);
    }
    fn model_ready(&mut self) -> bool {
        !self.model_missing
    }
    fn submit(&mut self, pcm: Vec<f32>, _preview: bool) {
        self.jobs.push(pcm);
    }
}

fn controller(mic: Mic, app: App) -> Controller<Mic, App> {
    Controller::new(mic, app)
}

#[test]
fn hold_cycle_records_and_submits() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::KeyDown, 0);
    assert!(c.host.escape);
    c.handle(Input::KeyUp, 900);
    assert!(!c.host.escape);
    assert_eq!(c.host.jobs.len(), 1);
    assert_eq!(c.host.events, [UiEvent::Listening, UiEvent::Transcribing]);
    c.handle(Input::Transcribed, 950);
    c.handle(Input::Injected, 999);
    assert_eq!(c.host.events.last(), Some(&UiEvent::Idle));
}

#[test]
fn tap_during_a_slow_microphone_start_still_latches() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::KeyDown, 0);
    // The microphone took 900 ms to open; the release was queued meanwhile.
    c.restart_clock(900);
    c.handle(Input::KeyUp, 950);
    assert!(c.is_recording());
    assert!(c.host.jobs.is_empty());
}

#[test]
fn lost_microphone_still_transcribes_and_notifies() {
    let mic = Mic {
        lost: true,
        ..Mic::default()
    };
    let mut c = controller(mic, App::default());
    c.handle(Input::KeyDown, 0);
    c.handle(Input::KeyUp, 900);
    assert_eq!(c.host.jobs.len(), 1);
    assert!(c
        .host
        .events
        .contains(&UiEvent::Notice(NoticeKind::MicrophoneLost)));
}

#[test]
fn missing_microphone_notifies_and_stays_idle() {
    let mic = Mic {
        fail: true,
        ..Mic::default()
    };
    let mut c = controller(mic, App::default());
    c.handle(Input::KeyDown, 0);
    c.handle(Input::KeyUp, 900);
    assert_eq!(c.host.events, [UiEvent::Notice(NoticeKind::NoMicrophone)]);
    assert!(c.host.jobs.is_empty() && !c.host.escape);
}

#[test]
fn missing_model_notifies_without_recording() {
    let app = App {
        model_missing: true,
        ..App::default()
    };
    let mut c = controller(Mic::default(), app);
    c.handle(Input::KeyDown, 0);
    c.handle(Input::KeyUp, 900);
    assert_eq!(c.host.events, [UiEvent::Notice(NoticeKind::ModelMissing)]);
}

#[test]
fn escape_discards_without_submitting() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::KeyDown, 0);
    c.handle(Input::Cancel, 100);
    assert!(c.host.jobs.is_empty());
    assert_eq!(c.host.events.last(), Some(&UiEvent::Idle));
}

#[test]
fn time_limit_stops_recording() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::KeyDown, 1_000);
    c.tick(1_000 + MAX_RECORDING_MS - 1);
    assert!(c.host.jobs.is_empty());
    c.tick(1_000 + MAX_RECORDING_MS);
    assert_eq!(c.host.jobs.len(), 1);
}

struct Says(Result<&'static str, &'static str>);

impl Transcriber for Says {
    fn transcribe(&mut self, _: &[f32], _: Language, _hint: Option<&str>) -> Result<String> {
        self.0.map(str::to_owned).map_err(anyhow::Error::msg)
    }
}

#[derive(Default)]
struct Screen {
    pasted: u32,
    elevated: bool,
    fail_typing: bool,
}

impl Desktop for Screen {
    fn clipboard(&mut self) -> Result<ClipContent> {
        if self.fail_typing {
            anyhow::bail!("the clipboard is busy");
        }
        Ok(ClipContent::Empty)
    }
    fn set_clipboard_private(&mut self, _: &str) -> Result<()> {
        Ok(())
    }
    fn clear_clipboard(&mut self) -> Result<()> {
        Ok(())
    }
    fn paste(&mut self) -> Result<()> {
        self.pasted += 1;
        Ok(())
    }
    fn type_text(&mut self, _: &str) -> Result<()> {
        if self.fail_typing {
            anyhow::bail!("blocked");
        }
        Ok(())
    }
    fn modifiers_down(&mut self) -> bool {
        false
    }
    fn target_is_elevated(&mut self) -> bool {
        self.elevated
    }
    fn target_responds(&mut self) -> bool {
        true
    }
    fn clipboard_version(&mut self) -> u32 {
        0
    }
    fn sleep(&mut self, _: Duration) {}
}

type JobResult = (Vec<Input>, Option<String>, Option<NoticeKind>);

fn job(says: Says, screen: &mut Screen) -> JobResult {
    let mut inputs = Vec::new();
    let mut says = says;
    let (text, notice) = run_job(&mut says, screen, &[0.0], Language::Tr, None, |i| {
        inputs.push(i)
    });
    (inputs, text, notice)
}

#[test]
fn hiding_only_discards_a_dashboard_recording() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::Preview, 0);
    assert!(c.preview && c.is_recording());
    c.handle(Input::HidePreview, 80);
    assert!(!c.is_recording() && c.host.jobs.is_empty());
    c.handle(Input::KeyDown, 90);
    c.handle(Input::HidePreview, 100);
    assert!(!c.preview && c.is_recording());
    c.handle(Input::KeyUp, 1000);
    assert_eq!(c.host.jobs.len(), 1);
}

#[test]
fn preview_never_types_or_changes_clipboard() {
    let mut screen = Screen {
        fail_typing: true,
        ..Screen::default()
    };
    let mut inputs = Vec::new();
    let result = run_job_with_preview(
        true,
        &mut Says(Ok("Özel")),
        &mut screen,
        &[0.0],
        Language::Tr,
        None,
        |i| inputs.push(i),
    );
    assert_eq!(result, (Some("Özel".into()), None));
    assert_eq!(inputs, [Input::Transcribed, Input::Injected]);
    assert_eq!(screen.pasted, 0);
}

#[test]
fn job_injects_text_and_reports_both_stages() {
    let mut screen = Screen::default();
    let (inputs, text, notice) = job(Says(Ok("Merhaba.")), &mut screen);
    assert_eq!(inputs, [Input::Transcribed, Input::Injected]);
    assert_eq!(text.as_deref(), Some("Merhaba."));
    assert_eq!((notice, screen.pasted), (None, 1));
}

#[test]
fn transcribe_error_returns_to_idle() {
    let mut screen = Screen::default();
    let (inputs, text, notice) = job(Says(Err("boom")), &mut screen);
    assert_eq!(inputs, [Input::Failed]);
    assert_eq!((text, notice), (None, Some(NoticeKind::TranscribeFailed)));
}

#[test]
fn empty_text_injects_nothing() {
    let mut screen = Screen::default();
    let (inputs, text, _) = job(Says(Ok("")), &mut screen);
    assert_eq!(inputs, [Input::Transcribed, Input::Injected]);
    assert_eq!((text, screen.pasted), (None, 0));
}

#[test]
fn elevated_target_reports_copied_only() {
    let mut screen = Screen {
        elevated: true,
        ..Screen::default()
    };
    let (_, _, notice) = job(Says(Ok("Merhaba.")), &mut screen);
    assert_eq!(notice, Some(NoticeKind::CopiedOnly));
}

#[test]
fn lost_microphone_ends_a_latched_recording() {
    let mic = Mic {
        lost: true,
        ..Mic::default()
    };
    let mut c = controller(mic, App::default());
    c.handle(Input::KeyDown, 0);
    c.handle(Input::KeyUp, 100);
    c.tick(200);
    assert_eq!(c.host.jobs.len(), 1);
}

#[test]
fn reports_recording_and_paused() {
    let mut c = controller(Mic::default(), App::default());
    c.handle(Input::KeyDown, 0);
    assert!(c.is_recording() && !c.is_paused());
    c.handle(Input::KeyUp, 900);
    c.handle(Input::TogglePause, 950);
    assert!(!c.is_recording() && !c.is_paused(), "ignored while busy");
}

#[test]
fn a_failed_insert_is_not_reported_as_a_failed_transcription() {
    let mut screen = Screen {
        fail_typing: true,
        ..Screen::default()
    };
    let (_, text, notice) = job(Says(Ok("merhaba")), &mut screen);
    assert_eq!(text.as_deref(), Some("merhaba"));
    assert_eq!(notice, Some(NoticeKind::NotInserted));
}
