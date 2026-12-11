//! cpal capture. The stream lives on its own thread; audio stays in memory.

use super::resample::{self, TARGET_RATE};
use crate::state::MAX_RECORDING_MS;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

type LevelFn = Box<dyn Fn(f32) + Send + 'static>;

#[derive(Debug, Default)]
pub struct Captured {
    /// Mono, 16 kHz.
    pub pcm: Vec<f32>,
    pub device_lost: bool,
}

#[derive(Clone, Default)]
struct Shared {
    samples: Arc<Mutex<Vec<f32>>>,
    lost: Arc<AtomicBool>,
}

pub struct Recording {
    shared: Shared,
    rate: u32,
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

pub fn list_microphones() -> Vec<String> {
    let Ok(devices) = cpal::default_host().input_devices() else {
        return Vec::new();
    };
    devices.filter_map(|d| device_name(&d)).collect()
}

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_string())
}

/// An unknown or unplugged device name falls back to the system default.
fn pick_device(wanted: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    let named = wanted.and_then(|name| {
        host.input_devices()
            .ok()?
            .find(|d| device_name(d).as_deref() == Some(name))
    });
    named
        .or_else(|| host.default_input_device())
        .ok_or_else(|| anyhow!("no microphone found"))
}

pub fn start_recording(
    device: Option<&str>,
    on_level: impl Fn(f32) + Send + 'static,
) -> Result<Recording> {
    let wanted = device.map(str::to_owned);
    let shared = Shared::default();
    let thread_shared = shared.clone();
    let (stop, stopped) = channel::<()>();
    let (ready, started) = channel::<Result<u32>>();

    let thread = std::thread::spawn(move || {
        match open_stream(wanted.as_deref(), thread_shared, Box::new(on_level)) {
            Ok((stream, rate)) => {
                let _ = ready.send(Ok(rate));
                // Returns on stop() or when the Recording is dropped.
                let _ = stopped.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        }
    });

    let rate = started.recv().context("audio thread stopped")??;
    Ok(Recording {
        shared,
        rate,
        stop,
        thread,
    })
}

fn open_stream(
    wanted: Option<&str>,
    shared: Shared,
    on_level: LevelFn,
) -> Result<(cpal::Stream, u32)> {
    let device = pick_device(wanted)?;
    let supported = device
        .default_input_config()
        .context("microphone has no usable format")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;

    use cpal::SampleFormat as F;
    let stream = match format {
        F::F32 => build::<f32>(&device, config, shared, on_level),
        F::I16 => build::<i16>(&device, config, shared, on_level),
        F::U16 => build::<u16>(&device, config, shared, on_level),
        F::I32 => build::<i32>(&device, config, shared, on_level),
        other => Err(anyhow!("unsupported sample format {other}")),
    }?;
    stream.play().context("could not start the microphone")?;
    Ok((stream, rate))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Shared,
    on_level: LevelFn,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels;
    let cap = config.sample_rate as usize * (MAX_RECORDING_MS / 1000) as usize;
    let lost = shared.lost.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            let floats: Vec<f32> = data.iter().map(|&s| f32::from_sample(s)).collect();
            let mono = resample::downmix(&floats, channels);
            on_level(resample::level(&mono));
            if let Ok(mut buffer) = shared.samples.lock() {
                let room = cap.saturating_sub(buffer.len());
                buffer.extend_from_slice(&mono[..mono.len().min(room)]);
            }
        },
        move |error: cpal::Error| {
            use cpal::ErrorKind as K;
            // "Invalidated" also arrives when the Windows default device
            // changes, while this stream keeps capturing.
            if matches!(error.kind(), K::DeviceNotAvailable) {
                lost.store(true, Ordering::SeqCst);
            }
        },
        None,
    )?;
    Ok(stream)
}

impl Recording {
    pub fn device_lost(&self) -> bool {
        self.shared.lost.load(Ordering::SeqCst)
    }

    pub fn stop(self) -> Captured {
        let _ = self.stop.send(());
        // A panicked audio thread still leaves the samples captured so far.
        let _ = self.thread.join();
        let samples = self
            .shared
            .samples
            .lock()
            .map(|mut b| std::mem::take(&mut *b))
            .unwrap_or_default();
        let pcm = resample::to_mono_16k(&samples, 1, self.rate);
        debug_assert!(pcm.is_ok(), "resampling to {TARGET_RATE} failed");
        Captured {
            pcm: pcm.unwrap_or_default(),
            device_lost: self.shared.lost.load(Ordering::SeqCst),
        }
    }
}
