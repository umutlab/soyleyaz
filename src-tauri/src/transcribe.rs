//! Local Whisper transcription. Voice activity detection stops hallucinations on silence.

use crate::audio::resample::TARGET_RATE;
use crate::config::Language;
use crate::vocabulary;
use anyhow::{Context, Result};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

pub trait Transcriber: Send {
    /// `hint` lists words the speaker is likely to use.
    fn transcribe(&mut self, pcm: &[f32], language: Language, hint: Option<&str>)
        -> Result<String>;
}

/// Whisper invents text for very short clips.
const MIN_SAMPLES: usize = 4_800; // 0.3 s at 16 kHz
const MAX_THREADS: usize = 8;

/// ggml crashes when two threads initialise or run it at once.
static NATIVE: Mutex<()> = Mutex::new(());

fn native_lock() -> MutexGuard<'static, ()> {
    // The guarded value is `()`, so a poisoned lock is still safe to use.
    NATIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A run can fail for good, say after a driver reset. The engine is then built
/// again and the same speech tried once more, so a long dictation is not lost.
pub struct Recovering<'a, E, F> {
    pub engine: &'a mut Option<E>,
    pub reload: F,
}

impl<E: Transcriber, F: FnMut() -> Option<E> + Send> Transcriber for Recovering<'_, E, F> {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        language: Language,
        hint: Option<&str>,
    ) -> Result<String> {
        let once = |engine: &mut Option<E>| {
            let ready = engine.as_mut().context("no speech model")?;
            ready.transcribe(pcm, language, hint)
        };
        once(self.engine).or_else(|_| {
            // Freed first so two models never sit in video memory.
            drop(self.engine.take());
            *self.engine = (self.reload)();
            once(self.engine).inspect_err(|_| *self.engine = None)
        })
    }
}

pub struct WhisperEngine {
    // The state keeps the model context alive and is reused between runs.
    state: WhisperState,
    // Run separately: whisper.cpp ignores the VAD flags of `full_with_state`.
    vad: WhisperVadContext,
}

#[derive(serde::Serialize)]
pub struct Segment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

impl WhisperEngine {
    pub fn file_segments(
        &mut self,
        pcm: &[f32],
        language: Language,
        hint: Option<&str>,
    ) -> Result<Vec<Segment>> {
        // VAD may have skipped inference, leaving an earlier utterance in state.
        let text = self.transcribe(pcm, language, hint)?;
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let _native = native_lock();
        let duration = pcm.len() as i64 * 1000 / i64::from(TARGET_RATE);
        let mut cues = Vec::new();
        let mut last = 0;
        for segment in self.state.as_iter() {
            let text = clean_text(&segment.to_str_lossy()?);
            if text.is_empty() {
                continue;
            }
            // Whisper reports centiseconds, including possible padding.
            let start_ms = (segment.start_timestamp() * 10).clamp(last, duration);
            let end_ms = (segment.end_timestamp() * 10).clamp(start_ms, duration);
            if end_ms > start_ms {
                cues.push(Segment {
                    start_ms,
                    end_ms,
                    text,
                });
                last = end_ms;
            } else if let Some(previous) = cues.last_mut() {
                previous.text.push(' ');
                previous.text.push_str(&text);
            }
        }
        if cues.is_empty() {
            cues.push(Segment {
                start_ms: 0,
                end_ms: duration,
                text,
            });
        }
        Ok(cues)
    }

    pub fn load(model: &Path, vad: &Path, use_gpu: bool) -> Result<Self> {
        let model = model.to_str().context("model path is not valid UTF-8")?;
        let vad = vad.to_str().context("model path is not valid UTF-8")?;
        let _native = native_lock();
        // Routes native logging into the (disabled) log facade instead of stderr.
        whisper_rs::install_logging_hooks();
        let mut params = WhisperContextParameters::default();
        params.use_gpu(use_gpu);
        let context = WhisperContext::new_with_params(model, params)
            .context("could not load the speech model")?;
        let state = context
            .create_state()
            .context("could not start the speech model")?;
        let vad = WhisperVadContext::new(vad, WhisperVadContextParams::default())
            .context("could not load the voice detection model")?;
        let mut engine = Self { state, vad };
        engine.warm_up()?;
        Ok(engine)
    }

    /// The first GPU run compiles shaders and can take many seconds; pay that at
    /// load time instead of on the user's first dictation.
    fn warm_up(&mut self) -> Result<()> {
        let silence = vec![0.0; TARGET_RATE as usize];
        self.state
            .full(full_params(Language::En), &silence)
            .context("the speech model failed to run")?;
        Ok(())
    }

    fn has_speech(&mut self, pcm: &[f32]) -> Result<bool> {
        let segments = self
            .vad
            .segments_from_samples(WhisperVadParams::default(), pcm)
            .context("voice detection failed")?;
        Ok(segments.num_segments() > 0)
    }
}

/// Returns the engine and whether it runs on the GPU.
pub fn load_with_fallback(model: &Path, vad: &Path) -> Result<(WhisperEngine, bool)> {
    match WhisperEngine::load(model, vad, true) {
        Ok(engine) => Ok((engine, true)),
        Err(_) => Ok((WhisperEngine::load(model, vad, false)?, false)),
    }
}

impl Transcriber for WhisperEngine {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        language: Language,
        hint: Option<&str>,
    ) -> Result<String> {
        let _native = native_lock();
        if pcm.len() < MIN_SAMPLES || !self.has_speech(pcm)? {
            return Ok(String::new());
        }
        let hint = hint.filter(|h| !h.contains('\0'));
        let text = self.run(pcm, language, hint)?;
        // Checked by running again, so real speech that happens to match survives.
        if hint.is_some_and(|h| vocabulary::is_echo(&text, h)) {
            return self.run(pcm, language, None);
        }
        Ok(text)
    }
}

impl WhisperEngine {
    fn run(&mut self, pcm: &[f32], language: Language, hint: Option<&str>) -> Result<String> {
        let mut params = full_params(language);
        if let Some(hint) = hint {
            // whisper-rs never frees this copy: at most about 2 KB per
            // dictation with a full dictionary.
            params.set_initial_prompt(hint);
        }
        self.state
            .full(params, pcm)
            .context("transcription failed")?;
        let raw: String = self
            .state
            .as_iter()
            .map(|segment| segment.to_str_lossy().map(|t| t.into_owned()))
            .collect::<Result<_, _>>()?;
        Ok(clean_text(&raw))
    }
}

fn full_params<'a>(language: Language) -> FullParams<'a, 'a> {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(match language {
        Language::Tr => "tr",
        Language::En => "en",
        Language::Auto => "auto",
    }));
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    params.set_n_threads(cores.min(MAX_THREADS) as i32);
    params.set_no_context(true);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params
}

/// Drops non-speech markers such as `[MÜZİK]` and normalises whitespace.
pub fn clean_text(raw: &str) -> String {
    let mut text = raw.to_owned();
    while let Some(start) = text.find('[') {
        let Some(length) = text[start..].find(']') else {
            break;
        };
        text.replace_range(start..=start + length, " ");
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let wraps =
        |open: char, close: char| text.len() > 1 && text.starts_with(open) && text.ends_with(close);
    // "(a) or (b)" starts and ends with brackets but is speech.
    let one_pair = text.matches('(').count() == 1;
    if (one_pair && wraps('(', ')'))
        || wraps('*', '*')
        || text.chars().all(|c| c == '♪' || c == ' ')
    {
        return String::new();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_trims_and_collapses_spaces() {
        assert_eq!(clean_text("  Merhaba,   dünya. \n"), "Merhaba, dünya.");
    }

    #[test]
    fn clean_drops_non_speech_tags() {
        for tag in ["[MÜZİK]", " (Müzik) ", "[BLANK_AUDIO]", "*alkış*", "♪"] {
            assert_eq!(clean_text(tag), "", "{tag}");
        }
        assert_eq!(clean_text("Tamam. [BLANK_AUDIO]"), "Tamam.");
    }

    #[test]
    fn clean_keeps_punctuation_turkish_letters_and_spoken_parentheses() {
        let text = "Şu iş (acil olan) bitti mi? Çığ, öğün!";
        assert_eq!(clean_text(text), text);
    }

    // Needs the pinned tiny and VAD models: see scripts/fetch-test-models.ps1.
    mod with_model {
        use super::*;
        use std::path::PathBuf;

        fn file(name: &str) -> PathBuf {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
        }

        fn engine() -> WhisperEngine {
            WhisperEngine::load(
                &file("target/test-models/ggml-tiny-q5_1.bin"),
                &file("target/test-models/ggml-silero-v5.1.2.bin"),
                true,
            )
            .unwrap()
        }

        #[test]
        #[ignore = "needs models"]
        fn silence_gives_empty_text() {
            let text = engine().transcribe(&vec![0.0; 32_000], Language::Tr, None);
            assert_eq!(text.unwrap(), "");
        }

        #[test]
        #[ignore = "needs models"]
        fn fixture_is_transcribed() {
            let mut reader = hound::WavReader::open(file("tests/fixtures/sample.wav")).unwrap();
            let pcm: Vec<f32> = reader
                .samples::<i16>()
                .map(|s| f32::from(s.unwrap()) / 32_768.0)
                .collect();
            let mut engine = engine();
            // Twice: the second run must not be affected by the first.
            for _ in 0..2 {
                let text = engine
                    .transcribe(&pcm, Language::Auto, Some("Dikte, Tauri."))
                    .unwrap()
                    .to_lowercase();
                assert!(text.contains("weather") || text.contains("hava"), "{text}");
            }
            let cues = engine.file_segments(&pcm, Language::Auto, None).unwrap();
            assert!(!cues.is_empty());
            let mut previous = 0;
            for cue in cues {
                assert!(cue.start_ms >= previous && cue.end_ms > cue.start_ms);
                assert!(cue.end_ms <= pcm.len() as i64 / 16);
                previous = cue.end_ms;
            }
            // The state still contains the previous speech when VAD skips silence.
            assert!(engine
                .file_segments(&[0.0; 4000], Language::Auto, None)
                .unwrap()
                .is_empty());
        }
    }

    struct Fake(Result<&'static str, &'static str>);

    impl Transcriber for Fake {
        fn transcribe(&mut self, _: &[f32], _: Language, _: Option<&str>) -> Result<String> {
            self.0.map(str::to_owned).map_err(anyhow::Error::msg)
        }
    }

    fn recover(first: Fake, reloaded: Option<Fake>) -> (Option<String>, u32, bool) {
        let mut engine = Some(first);
        let mut reloaded = reloaded;
        let mut loads = 0;
        let text = Recovering {
            engine: &mut engine,
            reload: || {
                loads += 1;
                reloaded.take()
            },
        }
        .transcribe(&[], Language::Tr, None)
        .ok();
        (text, loads, engine.is_some())
    }

    #[test]
    fn a_working_engine_is_not_reloaded() {
        assert_eq!(recover(Fake(Ok("a")), None), (Some("a".into()), 0, true));
    }

    #[test]
    fn a_broken_engine_is_replaced_and_the_same_speech_tried_again() {
        let result = recover(Fake(Err("device lost")), Some(Fake(Ok("a"))));
        assert_eq!(result, (Some("a".into()), 1, true));
    }

    #[test]
    fn an_engine_that_fails_twice_is_not_kept() {
        let result = recover(Fake(Err("x")), Some(Fake(Err("x"))));
        assert_eq!(result, (None, 1, false));
    }

    #[test]
    fn brackets_around_parts_of_speech_do_not_erase_it() {
        assert_eq!(clean_text("(a) veya (b)"), "(a) veya (b)");
        assert_eq!(clean_text("(müzik çalıyor)"), "");
    }
}
