//! Turns state machine effects into calls on the microphone, hotkeys, UI and worker.

use crate::audio::capture::Captured;
use crate::config::Language;
use crate::inject::{inject, Desktop, Outcome};
use crate::state::{step, Effect, Input, Machine, Phase, MAX_RECORDING_MS};
use crate::transcribe::Transcriber;
use anyhow::Result;
use serde::Serialize;

pub trait Recorder {
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Captured;
    /// The device disappeared while recording.
    fn lost(&self) -> bool;
}

pub trait Host {
    fn grab_escape(&mut self, grab: bool);
    fn emit(&mut self, event: UiEvent);
    /// `false` while the model is missing, so no speech gets recorded and lost.
    fn model_ready(&mut self) -> bool;
    /// Hands audio to the transcription thread, which reports back with inputs.
    fn submit(&mut self, pcm: Vec<f32>, preview: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "notice", rename_all = "kebab-case")]
pub enum UiEvent {
    Idle,
    Listening,
    Transcribing,
    Paused,
    Notice(NoticeKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeKind {
    NoMicrophone,
    MicrophoneLost,
    ModelMissing,
    ModelFailed,
    CopiedOnly,
    NotInserted,
    GpuUnavailable,
    ShortcutTaken,
    TranscribeFailed,
    UpdateAvailable,
}

pub struct Controller<R: Recorder, H: Host> {
    machine: Machine,
    recorder: R,
    host: H,
    preview: bool,
}

impl<R: Recorder, H: Host> Controller<R, H> {
    pub fn new(recorder: R, host: H) -> Self {
        Self {
            machine: Machine::default(),
            recorder,
            host,
            preview: false,
        }
    }

    pub fn handle(&mut self, input: Input, now_ms: u64) {
        let input = match input {
            Input::HidePreview if self.preview => Input::Cancel,
            Input::HidePreview => return,
            other => other,
        };
        let before = ui_state(self.machine.phase);
        self.apply(input, now_ms);
        let after = ui_state(self.machine.phase);
        if before != after {
            self.host.emit(after);
        }
    }

    /// Call periodically; ends a recording that reached the time limit.
    pub fn tick(&mut self, now_ms: u64) {
        if let Phase::Recording { since_ms, .. } = self.machine.phase {
            if now_ms.saturating_sub(since_ms) >= MAX_RECORDING_MS || self.recorder.lost() {
                self.handle(Input::TimeLimit, now_ms);
            }
        }
    }

    /// Opening a microphone can take a second. Hold and time limits count from
    /// when audio actually started, so a quick tap is not mistaken for a hold.
    pub fn restart_clock(&mut self, now_ms: u64) {
        if let Phase::Recording { since_ms, .. } = &mut self.machine.phase {
            *since_ms = now_ms;
        }
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.machine.phase, Phase::Recording { .. })
    }

    pub fn is_paused(&self) -> bool {
        self.machine.phase == Phase::Paused
    }

    fn apply(&mut self, input: Input, now_ms: u64) {
        let (machine, effects) = step(self.machine, input, now_ms);
        self.machine = machine;
        for effect in effects {
            match effect {
                Effect::StartCapture => {
                    self.preview = input == Input::Preview;
                    if let Some(notice) = self.start_capture() {
                        self.host.emit(UiEvent::Notice(notice));
                        self.apply(Input::Failed, now_ms);
                        return;
                    }
                }
                Effect::StopAndTranscribe => self.finish_capture(),
                Effect::DiscardCapture => {
                    self.recorder.stop();
                }
                Effect::GrabEscape => self.host.grab_escape(true),
                Effect::ReleaseEscape => self.host.grab_escape(false),
            }
        }
    }

    fn start_capture(&mut self) -> Option<NoticeKind> {
        if !self.host.model_ready() {
            return Some(NoticeKind::ModelMissing);
        }
        self.recorder
            .start()
            .err()
            .map(|_| NoticeKind::NoMicrophone)
    }

    fn finish_capture(&mut self) {
        let captured = self.recorder.stop();
        if captured.device_lost {
            self.host.emit(UiEvent::Notice(NoticeKind::MicrophoneLost));
        }
        self.host.submit(captured.pcm, self.preview);
    }
}

fn ui_state(phase: Phase) -> UiEvent {
    match phase {
        Phase::Idle => UiEvent::Idle,
        Phase::Recording { .. } => UiEvent::Listening,
        Phase::Transcribing | Phase::Injecting => UiEvent::Transcribing,
        Phase::Paused => UiEvent::Paused,
    }
}

/// Transcribes and inserts one recording. `report` feeds the state machine.
pub fn run_job(
    transcriber: &mut dyn Transcriber,
    desktop: &mut impl Desktop,
    pcm: &[f32],
    language: Language,
    hint: Option<&str>,
    report: impl FnMut(Input),
) -> (Option<String>, Option<NoticeKind>) {
    run_job_with_preview(false, transcriber, desktop, pcm, language, hint, report)
}

pub fn run_job_with_preview(
    preview: bool,
    transcriber: &mut dyn Transcriber,
    desktop: &mut impl Desktop,
    pcm: &[f32],
    language: Language,
    hint: Option<&str>,
    mut report: impl FnMut(Input),
) -> (Option<String>, Option<NoticeKind>) {
    let Ok(text) = transcriber.transcribe(pcm, language, hint) else {
        report(Input::Failed);
        return (None, Some(NoticeKind::TranscribeFailed));
    };
    report(Input::Transcribed);
    if text.is_empty() {
        report(Input::Injected);
        return (None, None);
    }
    if preview {
        report(Input::Injected);
        return (Some(text), None);
    }
    match inject(desktop, &text) {
        Ok(outcome) => {
            report(Input::Injected);
            let notice = match outcome {
                Outcome::Inserted => None,
                Outcome::LeftOnClipboard => Some(NoticeKind::CopiedOnly),
                Outcome::Withheld => Some(NoticeKind::NotInserted),
            };
            (Some(text), notice)
        }
        // The text is still returned so the tray can copy it.
        Err(_) => {
            report(Input::Failed);
            (Some(text), Some(NoticeKind::NotInserted))
        }
    }
}

#[cfg(test)]
mod tests;
