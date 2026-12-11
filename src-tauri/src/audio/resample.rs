//! Pure sample-format conversion.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

pub const TARGET_RATE: u32 = 16_000;
const CHUNK_FRAMES: usize = 1024;

/// Averages interleaved frames into one channel.
pub fn downmix(samples: &[f32], channels: u16) -> Vec<f32> {
    let width = usize::from(channels.max(1));
    samples
        .chunks_exact(width)
        .map(|frame| frame.iter().sum::<f32>() / width as f32)
        .collect()
}

pub fn to_mono_16k(samples: &[f32], channels: u16, rate: u32) -> anyhow::Result<Vec<f32>> {
    anyhow::ensure!(channels > 0 && rate > 0, "invalid audio format");
    let mono = downmix(samples, channels);
    if mono.is_empty() || rate == TARGET_RATE {
        return Ok(mono);
    }
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        TARGET_RATE as usize,
        CHUNK_FRAMES,
        1,
        FixedSync::Both,
    )?;
    let input = InterleavedSlice::new(&mono, 1, mono.len())?;
    let output = resampler.process_all(&input, mono.len(), None)?;
    Ok(output.take_data())
}

/// RMS loudness clamped to 0..=1, for level meters.
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    power.sqrt().clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_is_averaged() {
        let out = to_mono_16k(&[1.0, 0.0, 1.0, 0.0], 2, TARGET_RATE).unwrap();
        assert_eq!(out, [0.5, 0.5]);
    }

    #[test]
    fn one_second_of_48k_becomes_16000_samples() {
        let out = to_mono_16k(&vec![0.1; 48_000], 1, 48_000).unwrap();
        assert!((15_840..=16_160).contains(&out.len()), "{}", out.len());
    }

    #[test]
    fn one_second_of_44100_becomes_16000_samples() {
        let out = to_mono_16k(&vec![0.1; 44_100], 1, 44_100).unwrap();
        assert!((15_840..=16_160).contains(&out.len()), "{}", out.len());
    }

    #[test]
    fn mono_16k_is_unchanged() {
        assert_eq!(
            to_mono_16k(&[0.1, -0.2], 1, TARGET_RATE).unwrap(),
            [0.1, -0.2]
        );
    }

    #[test]
    fn empty_input_gives_empty() {
        assert!(to_mono_16k(&[], 2, 48_000).unwrap().is_empty());
    }

    #[test]
    fn zero_channels_or_rate_is_an_error() {
        assert!(to_mono_16k(&[0.1], 0, 48_000).is_err());
        assert!(to_mono_16k(&[0.1], 1, 0).is_err());
    }

    #[test]
    fn level_of_silence_is_zero_and_loud_is_clamped() {
        assert_eq!(level(&[0.0; 10]), 0.0);
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[3.0, -3.0]), 1.0);
    }
}
