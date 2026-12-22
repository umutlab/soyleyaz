//! State shared between the app's threads and commands.

use crate::config::{ModelId, Settings};
use crate::controller::NoticeKind;
use crate::history::History;
use crate::models::catalog::{spec, vad_spec, ModelSpec};
use crate::paths::AppPaths;
use crate::state::Input;
use crate::update::Release;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Instant;

pub enum EngineMsg {
    Reload,
    File(super::files::Chunk),
    Transcribe(Vec<f32>, bool),
}

pub struct Context {
    pub paths: AppPaths,
    pub settings: RwLock<Settings>,
    /// To the dictation state machine.
    pub inputs: Sender<Input>,
    pub engine: Sender<EngineMsg>,
    /// Session by default: the tray and the settings window can copy from it.
    pub history: Mutex<History>,
    /// Cancel flag of the running download, if any.
    pub download: Mutex<Option<Arc<AtomicBool>>>,
    /// The overlay stays up until then to show a notice.
    pub notice_until: Mutex<Option<Instant>>,
    pub idle: AtomicBool,
    pub paused: AtomicBool,
    /// The newer release found by the last check.
    pub update: Mutex<Option<Release>>,
    /// What the speech model runs on; empty while none is loaded.
    pub processor: Mutex<&'static str>,
    /// A notice raised before the windows were listening.
    pub pending_notice: Mutex<Option<NoticeKind>>,
}

/// Every guarded value stays valid if a holder panics, so poisoning is ignored.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Context {
    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn replace_settings(&self, settings: Settings) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings;
    }

    fn present(&self, spec: &ModelSpec) -> bool {
        // Size only: the hash is checked by the engine before loading.
        std::fs::metadata(self.paths.models_dir.join(spec.file))
            .is_ok_and(|m| m.len() == spec.bytes)
    }

    pub fn downloaded(&self, id: ModelId) -> bool {
        self.present(spec(id)) && self.present(vad_spec())
    }

    pub fn model_ready(&self) -> bool {
        self.downloaded(self.settings().model)
    }

    /// Finishing setup is optional: a downloaded model is enough to dictate.
    pub fn usable(&self) -> bool {
        self.settings().onboarded || self.model_ready()
    }
}

/// Notices that the settings window and overlay both understand.
pub const NOTICE_SECONDS: u64 = 4;

pub fn notice_name(kind: NoticeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
