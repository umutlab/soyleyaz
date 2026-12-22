//! The thread that owns the speech model and inserts text.

use super::context::{lock, Context, EngineMsg};
use super::overlay;
use crate::controller::{run_job_with_preview, NoticeKind, UiEvent};
use crate::inject::win::WinDesktop;
use crate::models::catalog::{spec, vad_spec};
use crate::models::download::{verify, verify_or_set_aside};
use crate::state::Input;
use crate::transcribe::{load_with_fallback, Recovering, WhisperEngine};
use crate::vocabulary;
use anyhow::Result;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const UNLOAD_AFTER: Duration = Duration::from_secs(5 * 60);

/// Blocks writers while the file is verified and then parsed by native code.
fn hold(path: &Path) -> std::io::Result<File> {
    const FILE_SHARE_READ: u32 = 1;
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

fn set_processor(app: &AppHandle, context: &Context, name: &'static str) {
    *lock(&context.processor) = name;
    let _ = app.emit_to("settings", "device-type", name);
}

fn load(app: &AppHandle, context: &Context) -> Result<WhisperEngine> {
    let model = spec(context.settings().model);
    let vad = vad_spec();
    let model_path = context.paths.models_dir.join(model.file);
    let vad_path = context.paths.models_dir.join(vad.file);
    // A damaged or swapped file must never reach the native parser. The files
    // stay locked against writers from the check until they are parsed.
    let held = (hold(&model_path)?, hold(&vad_path)?);
    let checked = verify(&model_path, model).and_then(|()| verify(&vad_path, vad));
    if let Err(error) = checked {
        // An open handle would block the rename.
        drop(held);
        let _ = verify_or_set_aside(&model_path, model);
        let _ = verify_or_set_aside(&vad_path, vad);
        let _ = app.emit_to("settings", "models-changed", ());
        return Err(error);
    }
    let (engine, gpu) = load_with_fallback(&model_path, &vad_path)?;
    set_processor(app, context, if gpu { "GPU" } else { "CPU" });
    if !gpu {
        overlay::show_event(app, context, UiEvent::Notice(NoticeKind::GpuUnavailable));
    }
    Ok(engine)
}

fn load_or_notify(app: &AppHandle, context: &Context) -> Option<WhisperEngine> {
    if !context.model_ready() {
        return None;
    }
    load(app, context)
        .map_err(|_| overlay::show_event(app, context, UiEvent::Notice(NoticeKind::ModelFailed)))
        .ok()
}

pub fn run(app: AppHandle, context: Arc<Context>, messages: Receiver<EngineMsg>) {
    let mut engine = None;
    let mut desktop = WinDesktop;
    loop {
        let message = messages.recv_timeout(UNLOAD_AFTER);
        let dictating = matches!(message, Ok(EngineMsg::Transcribe(..)));
        // A panic in whisper.cpp or a driver must not end the thread for good:
        // dictation would stay in Transcribing until the app restarts.
        let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            handle(&app, &context, &mut engine, &mut desktop, message)
        }));
        match handled {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => {
                engine = None;
                set_processor(&app, &context, "");
                if dictating {
                    let _ = context.inputs.send(Input::Failed);
                }
            }
        }
    }
}

/// `false` once the sender is gone and the thread should end.
fn handle(
    app: &AppHandle,
    context: &Context,
    engine: &mut Option<WhisperEngine>,
    desktop: &mut WinDesktop,
    message: Result<EngineMsg, RecvTimeoutError>,
) -> bool {
    {
        match message {
            Ok(EngineMsg::Reload) => {
                // Free the old model first so two never sit in video memory.
                drop(engine.take());
                set_processor(app, context, "");
                *engine = load_or_notify(app, context);
            }
            Ok(EngineMsg::File(chunk)) => {
                if engine.is_none() {
                    *engine = load_or_notify(app, context);
                }
                let settings = context.settings();
                let hint = vocabulary::prompt(&settings.dictionary);
                let result = match engine.as_mut() {
                    Some(model) => model
                        .file_segments(&chunk.pcm, settings.language, hint.as_deref())
                        .map_err(|_| "transcription-failed"),
                    None => Err("model-unavailable"),
                };
                if result.is_err() {
                    *engine = None;
                }
                let _ = chunk.reply.send(result);
            }
            Ok(EngineMsg::Transcribe(pcm, preview)) => {
                if engine.is_none() {
                    *engine = load_or_notify(app, context);
                }
                if engine.is_none() {
                    // A model that failed to load has already been reported.
                    if !context.model_ready() {
                        let missing = UiEvent::Notice(NoticeKind::ModelMissing);
                        overlay::show_event(app, context, missing);
                    }
                    let _ = context.inputs.send(Input::Failed);
                    return true;
                }
                let settings = context.settings();
                let hint = vocabulary::prompt(&settings.dictionary);
                let mut recovering = Recovering {
                    engine,
                    reload: || load_or_notify(app, context),
                };
                let mut writer = crate::writing::Writer {
                    inner: &mut recovering,
                    config: &context.paths.config_file,
                };
                let (text, notice) = run_job_with_preview(
                    preview,
                    &mut writer,
                    desktop,
                    &pcm,
                    settings.language,
                    hint.as_deref(),
                    |input| {
                        let _ = context.inputs.send(input);
                    },
                );
                if let Some(text) = text {
                    if preview || notice == Some(NoticeKind::NotInserted) {
                        let _ = app.emit_to("settings", "preview-result", (&text, preview));
                    }
                    lock(&context.history).push(text);
                    // Only the settings window shows the list.
                    let _ = app.emit_to("settings", "history-changed", ());
                }
                if let Some(kind) = notice {
                    overlay::show_event(app, context, UiEvent::Notice(kind));
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if context.settings().unload_when_idle {
                    set_processor(app, context, "");
                    *engine = None;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
    true
}
