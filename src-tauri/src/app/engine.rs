//! The thread that owns the speech model and inserts text.

use super::context::{lock, Context, EngineMsg};
use super::overlay;
use crate::controller::{run_job, NoticeKind, UiEvent};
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
        match messages.recv_timeout(UNLOAD_AFTER) {
            Ok(EngineMsg::Reload) => {
                // Free the old model first so two never sit in video memory.
                drop(engine.take());
                engine = load_or_notify(&app, &context);
            }
            Ok(EngineMsg::Transcribe(pcm)) => {
                if engine.is_none() {
                    engine = load_or_notify(&app, &context);
                }
                if engine.is_none() {
                    // A model that failed to load has already been reported.
                    if !context.model_ready() {
                        let missing = UiEvent::Notice(NoticeKind::ModelMissing);
                        overlay::show_event(&app, &context, missing);
                    }
                    let _ = context.inputs.send(Input::Failed);
                    continue;
                }
                let settings = context.settings();
                let hint = vocabulary::prompt(&settings.dictionary);
                let mut recovering = Recovering {
                    engine: &mut engine,
                    reload: || load_or_notify(&app, &context),
                };
                let (text, notice) = run_job(
                    &mut recovering,
                    &mut desktop,
                    &pcm,
                    settings.language,
                    hint.as_deref(),
                    |input| {
                        let _ = context.inputs.send(input);
                    },
                );
                if let Some(text) = text {
                    lock(&context.history).push(text);
                    // Only the settings window shows the list.
                    let _ = app.emit_to("settings", "history-changed", ());
                }
                if let Some(kind) = notice {
                    overlay::show_event(&app, &context, UiEvent::Notice(kind));
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if context.settings().unload_when_idle {
                    engine = None;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
