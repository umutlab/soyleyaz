//! Prints how long one transcription takes: `cargo run --release --example bench -- model vad wav`
use dikte_lib::config::Language;
use dikte_lib::transcribe::{load_with_fallback, Transcriber};
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(args.len() == 3, "usage: bench <model> <vad> <wav>");
    let mut reader = hound::WavReader::open(&args[2])?;
    let clip: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.map(|v| f32::from(v) / 32_768.0))
        .collect::<Result<_, _>>()?;
    let pcm: Vec<f32> = clip.iter().copied().cycle().take(160_000).collect();
    let loading = Instant::now();
    let (mut engine, gpu) = load_with_fallback(Path::new(&args[0]), Path::new(&args[1]))?;
    println!("load: {:?} gpu: {gpu}", loading.elapsed());
    for _ in 0..3 {
        let started = Instant::now();
        let text = engine.transcribe(&pcm, Language::Auto, None)?;
        println!("10 s audio: {:?}\n{text}", started.elapsed());
    }
    Ok(())
}
