//! Short tones that tell the user listening started or stopped.

use crate::audio::resample::TARGET_RATE;
use crate::controller::UiEvent;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

const RATE: u32 = 22_050;
const NOTE_SAMPLES: u32 = RATE * 7 / 100; // 70 ms
const VOLUME: f32 = 0.18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Start,
    Stop,
}

/// Remembers whether the app was listening, so only the edges make a sound.
#[derive(Debug, Default)]
pub struct Cues {
    listening: bool,
}

impl Cues {
    pub fn next(&mut self, event: UiEvent) -> Option<Cue> {
        // A notice is shown on top of the current state and changes nothing.
        if matches!(event, UiEvent::Notice(_)) {
            return None;
        }
        let was = self.listening;
        self.listening = event == UiEvent::Listening;
        match (was, self.listening) {
            (false, true) => Some(Cue::Start),
            (true, false) => Some(Cue::Stop),
            _ => None,
        }
    }
}

/// A 16-bit mono WAV with two soft notes: rising to start, falling to stop.
fn tone(cue: Cue) -> Vec<u8> {
    let notes = match cue {
        Cue::Start => [660.0, 880.0],
        Cue::Stop => [880.0, 660.0],
    };
    let samples: Vec<u8> = notes
        .into_iter()
        .flat_map(|hz: f32| {
            (0..NOTE_SAMPLES).flat_map(move |i| {
                // Fading in and out avoids clicks.
                let fade = (std::f32::consts::PI * i as f32 / NOTE_SAMPLES as f32).sin();
                let phase = std::f32::consts::TAU * hz * i as f32 / RATE as f32;
                ((phase.sin() * fade * VOLUME * f32::from(i16::MAX)) as i16).to_le_bytes()
            })
        })
        .collect();
    let size = samples.len() as u32;
    let mut wav = Vec::with_capacity(44 + samples.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&size.to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

/// Returns at once; a failed beep is not worth interrupting dictation for.
pub fn play(cue: Cue) {
    static START: OnceLock<Vec<u8>> = OnceLock::new();
    static STOP: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = match cue {
        Cue::Start => START.get_or_init(|| tone(Cue::Start)),
        Cue::Stop => STOP.get_or_init(|| tone(Cue::Stop)),
    };
    // SAFETY: with SND_MEMORY the pointer is a WAV image, and it lives in a
    // static, so it stays valid while the sound plays asynchronously.
    let _ = unsafe {
        PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
    };
}

/// The speakers can carry the start tone into the microphone, where it would
/// pass for speech. Silencing keeps the timing of everything after it.
pub fn mute_start_tone(pcm: Vec<f32>) -> Vec<f32> {
    let length = (NOTE_SAMPLES * 2) as usize * TARGET_RATE as usize / RATE as usize;
    // Covers the playback delay as well.
    let muted = length + TARGET_RATE as usize / 50;
    pcm.into_iter()
        .enumerate()
        .map(|(i, sample)| if i < muted { 0.0 } else { sample })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{NoticeKind, UiEvent};

    #[test]
    fn cues_follow_listening_only() {
        let mut cues = Cues::default();
        assert_eq!(cues.next(UiEvent::Listening), Some(Cue::Start));
        assert_eq!(cues.next(UiEvent::Notice(NoticeKind::MicrophoneLost)), None);
        assert_eq!(cues.next(UiEvent::Transcribing), Some(Cue::Stop));
        assert_eq!(cues.next(UiEvent::Idle), None);
        assert_eq!(cues.next(UiEvent::Listening), Some(Cue::Start));
        assert_eq!(cues.next(UiEvent::Idle), Some(Cue::Stop), "cancelled");
    }

    #[test]
    fn tones_are_valid_short_wav_files() {
        for cue in [Cue::Start, Cue::Stop] {
            let wav = tone(cue);
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            let data = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(data, wav.len() - 44);
            assert!(data <= RATE as usize / 5 * 2, "under 200 ms");
        }
        assert_ne!(tone(Cue::Start), tone(Cue::Stop));
    }

    #[test]
    fn the_start_tone_is_removed_from_the_recording() {
        let pcm = mute_start_tone(vec![1.0; 16_000]);
        assert_eq!(pcm.len(), 16_000);
        assert!(pcm[..2_400].iter().all(|s| *s == 0.0));
        assert!(pcm[3_200..].iter().all(|s| *s == 1.0));
        assert_eq!(mute_start_tone(vec![1.0; 10]), vec![0.0; 10]);
    }
}
