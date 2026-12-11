//! The thread that owns the speech model and inserts text.

use super::context::{lock, Context, EngineMsg};
use super::overlay;
use crate::controller::{run_job, NoticeKind, UiEvent};
use crate::inject::win::WinDesktop;
use crate::models::catalog::{spec, vad_spec};
use crate::models::download::verify;
use crate::state::Input;
use crate::transcribe::{load_with_fallback, WhisperEngine};
use anyhow::Result;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;

const UNLOAD_AFTER: Duration = Duration::from_secs(5 * 60);

fn load(context: &Context) -> Result<WhisperEngine> {
    let model = spec(context.settings().model);
    let vad = vad_spec();
    let model_path = context.paths.models_dir.join(model.file);
    let vad_path = context.paths.models_dir.join(vad.file);
    // A damaged or swapped file must never reach the native parser.
    verify(&model_path, model)?;
    verify(&vad_path, vad)?;
    Ok(load_with_fallback(&model_path, &vad_path)?.0)
}

fn load_or_notify(app: &AppHandle, context: &Context) -> Option<WhisperEngine> {
    if !context.model_ready() {
        return None;
    }
    load(context)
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
                let Some(ready) = engine.as_mut() else {
                    let _ = context.inputs.send(Input::Failed);
                    continue;
                };
                let language = context.settings().language;
                let (text, notice) = run_job(ready, &mut desktop, &pcm, language, |input| {
                    let _ = context.inputs.send(input);
                });
                if let Some(text) = text {
                    *lock(&context.last_text) = Some(text);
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
