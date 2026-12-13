//! The controller thread and its connections to the microphone and UI.

use super::context::{Context, EngineMsg};
use super::{overlay, shortcuts, tray};
use crate::audio::capture::{start_recording, Captured, Recording};
use crate::controller::{Controller, Host, Recorder, UiEvent};
use crate::sound::{self, Cues};
use crate::state::Input;
use anyhow::Result;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

const TICK: Duration = Duration::from_millis(200);
const RECORDING_TICK: Duration = Duration::from_millis(20);
const LEVEL_INTERVAL: Duration = Duration::from_millis(50);

/// Starts the microphone and streams its loudness to `target` windows.
pub fn record_with_levels(
    app: &AppHandle,
    device: Option<&str>,
    target: &'static str,
) -> Result<Recording> {
    let app = app.clone();
    let last = std::sync::Mutex::new(Instant::now());
    start_recording(device, move |level| {
        let Ok(mut last) = last.try_lock() else {
            return;
        };
        if last.elapsed() >= LEVEL_INTERVAL {
            *last = Instant::now();
            let _ = app.emit_to(target, "mic-level", level);
            if target == overlay::LABEL {
                let _ = app.emit_to("settings", "record-level", level);
            }
        }
    })
}

struct Mic {
    app: AppHandle,
    context: Arc<Context>,
    recording: Option<Recording>,
}

impl Recorder for Mic {
    fn start(&mut self) -> Result<()> {
        let device = self.context.settings().microphone;
        self.recording = Some(record_with_levels(
            &self.app,
            device.as_deref(),
            overlay::LABEL,
        )?);
        Ok(())
    }

    fn lost(&self) -> bool {
        self.recording.as_ref().is_some_and(Recording::device_lost)
    }

    fn stop(&mut self) -> Captured {
        let captured = self
            .recording
            .take()
            .map(Recording::stop)
            .unwrap_or_default();
        if !self.context.settings().sounds {
            return captured;
        }
        Captured {
            pcm: sound::mute_start_tone(captured.pcm),
            ..captured
        }
    }
}

struct AppHost {
    app: AppHandle,
    context: Arc<Context>,
    cues: Cues,
}

impl Host for AppHost {
    fn grab_escape(&mut self, grab: bool) {
        shortcuts::grab_escape(&self.app, &self.context, grab);
    }

    fn emit(&mut self, event: UiEvent) {
        // Always tracked, so switching sounds on mid-recording stays consistent.
        if let Some(cue) = self.cues.next(event) {
            if self.context.settings().sounds {
                sound::play(cue);
            }
        }
        overlay::show_event(&self.app, &self.context, event);
    }

    fn model_ready(&mut self) -> bool {
        self.context.model_ready()
    }

    fn submit(&mut self, pcm: Vec<f32>, preview: bool) {
        let sent = self
            .context
            .engine
            .send(EngineMsg::Transcribe(pcm, preview));
        // Without an engine thread nobody would ever leave Transcribing.
        if sent.is_err() {
            let _ = self.context.inputs.send(Input::Failed);
        }
    }
}

pub fn run(app: AppHandle, context: Arc<Context>, inputs: Receiver<Input>) {
    let started = Instant::now();
    let mic = Mic {
        app: app.clone(),
        context: context.clone(),
        recording: None,
    };
    let host = AppHost {
        app: app.clone(),
        context: context.clone(),
        cues: Cues::default(),
    };
    let mut controller = Controller::new(mic, host);
    loop {
        let now = || started.elapsed().as_millis() as u64;
        let wait = if controller.is_recording() {
            RECORDING_TICK
        } else {
            TICK
        };
        match inputs.recv_timeout(wait) {
            Ok(input) => {
                let was_recording = controller.is_recording();
                controller.handle(input, now());
                if !was_recording && controller.is_recording() {
                    controller.restart_clock(now());
                }
                if input == Input::TogglePause {
                    context
                        .paused
                        .store(controller.is_paused(), Ordering::SeqCst);
                    // The menu item toggled itself even if the request was ignored.
                    let _ = tray::relabel(&app, &context);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                controller.tick(now());
                overlay::hide_when_done(&app, &context);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // With the shortcut's modifiers held, Esc does not match the global
        // hotkey (Ctrl+Shift+Esc), so the key itself is checked as well.
        if controller.is_recording() && escape_down() {
            controller.handle(Input::Cancel, now());
        }
    }
}

fn escape_down() -> bool {
    // SAFETY: takes a plain key code; the high bit means "down".
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0 }
}
