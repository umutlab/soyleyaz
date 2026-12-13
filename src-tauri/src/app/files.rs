//! Only accepts decoded, bounded 16 kHz mono samples. No filesystem access.
use super::context::{Context, EngineMsg};
use crate::audio::resample::TARGET_RATE;
use crate::transcribe::Segment;
use std::sync::{mpsc, Arc};
use tauri::ipc::{InvokeBody, Request};
use tauri::State;

type Reply = Result<Vec<Segment>, &'static str>;

pub struct Chunk {
    pub pcm: Vec<f32>,
    pub reply: mpsc::Sender<Reply>,
}

fn decode(bytes: &[u8]) -> Result<Vec<f32>, &'static str> {
    let (samples, remainder) = bytes.as_chunks::<4>();
    if samples.is_empty() || samples.len() > 30 * TARGET_RATE as usize || !remainder.is_empty() {
        return Err("invalid-pcm");
    }
    samples
        .iter()
        .map(|chunk| {
            let sample = f32::from_le_bytes(*chunk);
            if sample.is_finite() {
                Ok(sample.clamp(-1.0, 1.0))
            } else {
                Err("invalid-pcm")
            }
        })
        .collect()
}

#[tauri::command]
pub async fn file_chunk(
    context: State<'_, Arc<Context>>,
    request: Request<'_>,
) -> Result<Vec<Segment>, &'static str> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("invalid-pcm");
    };
    let pcm = decode(bytes)?;
    let (reply, rx) = mpsc::channel();
    context
        .engine
        .send(EngineMsg::File(Chunk { pcm, reply }))
        .map_err(|_| "engine-unavailable")?;
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|_| "engine-unavailable")?
        .map_err(|_| "engine-unavailable")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_and_oversize_audio_are_rejected() {
        assert!(decode(&[]).is_err());
        assert!(decode(&[0; 3]).is_err());
        assert!(decode(&f32::NAN.to_le_bytes()).is_err());
        assert!(decode(&vec![0; 30 * TARGET_RATE as usize * 4 + 4]).is_err());
        assert_eq!(decode(&1.1_f32.to_le_bytes()).unwrap(), vec![1.0]);
        assert_eq!(decode(&(-0.5_f32).to_le_bytes()).unwrap(), vec![-0.5]);
    }
}
