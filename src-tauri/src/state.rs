//! Pure dictation state machine: shortcut handling with no I/O.

pub const TAP_THRESHOLD_MS: u64 = 400;
pub const MAX_RECORDING_MS: u64 = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Recording {
        latched: bool,
        since_ms: u64,
    },
    Transcribing,
    Injecting,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Preview,
    HidePreview,
    KeyDown,
    KeyUp,
    Cancel,
    TimeLimit,
    Transcribed,
    Injected,
    Failed,
    TogglePause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    StartCapture,
    StopAndTranscribe,
    DiscardCapture,
    GrabEscape,
    ReleaseEscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Machine {
    pub phase: Phase,
    pub key_held: bool,
}

/// Returns the next machine and the side effects the caller must perform.
pub fn step(m: Machine, input: Input, now_ms: u64) -> (Machine, Vec<Effect>) {
    // Auto-repeat of a held shortcut must not start or stop anything.
    if input == Input::KeyDown && m.key_held {
        return (m, Vec::new());
    }
    let key_held = match input {
        Input::KeyDown => true,
        Input::KeyUp => false,
        _ => m.key_held,
    };
    let (phase, effects) = transition(m.phase, input, now_ms);
    (Machine { phase, key_held }, effects)
}

fn transition(phase: Phase, input: Input, now_ms: u64) -> (Phase, Vec<Effect>) {
    use Effect::*;
    let finish = || (Phase::Transcribing, vec![StopAndTranscribe, ReleaseEscape]);
    let discard = |next| (next, vec![DiscardCapture, ReleaseEscape]);

    match (phase, input) {
        (Phase::Idle, Input::Preview) => (
            Phase::Recording {
                latched: true,
                since_ms: now_ms,
            },
            vec![StartCapture, GrabEscape],
        ),
        (Phase::Recording { .. }, Input::Preview) => finish(),
        (Phase::Idle, Input::KeyDown) => (
            Phase::Recording {
                latched: false,
                since_ms: now_ms,
            },
            vec![StartCapture, GrabEscape],
        ),
        (Phase::Recording { latched: true, .. }, Input::KeyDown) => finish(),
        (
            Phase::Recording {
                latched: false,
                since_ms,
            },
            Input::KeyUp,
        ) => {
            if now_ms.saturating_sub(since_ms) >= TAP_THRESHOLD_MS {
                finish()
            } else {
                (
                    Phase::Recording {
                        latched: true,
                        since_ms,
                    },
                    Vec::new(),
                )
            }
        }
        (Phase::Recording { .. }, Input::TimeLimit) => finish(),
        (Phase::Recording { .. }, Input::Cancel | Input::Failed) => discard(Phase::Idle),
        (Phase::Recording { .. }, Input::TogglePause) => discard(Phase::Paused),
        (Phase::Transcribing, Input::Transcribed) => (Phase::Injecting, Vec::new()),
        (Phase::Injecting, Input::Injected) => (Phase::Idle, Vec::new()),
        (Phase::Transcribing | Phase::Injecting, Input::Failed) => (Phase::Idle, Vec::new()),
        (Phase::Idle, Input::TogglePause) => (Phase::Paused, Vec::new()),
        (Phase::Paused, Input::TogglePause) => (Phase::Idle, Vec::new()),
        (unchanged, _) => (unchanged, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::Effect::*;
    use super::Input::*;
    use super::*;

    fn run(inputs: &[(Input, u64)]) -> (Phase, Vec<Effect>) {
        let (machine, effects) = inputs.iter().fold(
            (Machine::default(), Vec::new()),
            |(m, mut all), &(input, at)| {
                let (next, effects) = step(m, input, at);
                all.extend(effects);
                (next, all)
            },
        );
        (machine.phase, effects)
    }

    #[test]
    fn hold_and_release_transcribes() {
        let (phase, fx) = run(&[(KeyDown, 0), (KeyUp, 900)]);
        assert_eq!(phase, Phase::Transcribing);
        assert_eq!(
            fx,
            [StartCapture, GrabEscape, StopAndTranscribe, ReleaseEscape]
        );
    }

    #[test]
    fn short_tap_latches_until_second_press() {
        let (phase, _) = run(&[(KeyDown, 0), (KeyUp, 399)]);
        assert_eq!(
            phase,
            Phase::Recording {
                latched: true,
                since_ms: 0
            }
        );
        let (phase, _) = run(&[(KeyDown, 0), (KeyUp, 399), (KeyDown, 2000)]);
        assert_eq!(phase, Phase::Transcribing);
    }

    #[test]
    fn release_at_threshold_counts_as_hold() {
        assert_eq!(run(&[(KeyDown, 0), (KeyUp, 400)]).0, Phase::Transcribing);
    }

    #[test]
    fn autorepeat_is_ignored() {
        let (phase, fx) = run(&[(KeyDown, 0), (KeyDown, 30), (KeyDown, 60)]);
        assert!(matches!(phase, Phase::Recording { latched: false, .. }));
        assert_eq!(fx, [StartCapture, GrabEscape]);
    }

    #[test]
    fn escape_discards() {
        let (phase, fx) = run(&[(KeyDown, 0), (Cancel, 100)]);
        assert_eq!(phase, Phase::Idle);
        assert_eq!(fx[2..], [DiscardCapture, ReleaseEscape]);
    }

    #[test]
    fn release_after_escape_does_nothing() {
        let (phase, fx) = run(&[(KeyDown, 0), (Cancel, 100), (KeyUp, 900)]);
        assert_eq!(phase, Phase::Idle);
        assert_eq!(fx.len(), 4);
    }

    #[test]
    fn time_limit_transcribes() {
        let (phase, _) = run(&[(KeyDown, 0), (TimeLimit, MAX_RECORDING_MS)]);
        assert_eq!(phase, Phase::Transcribing);
    }

    #[test]
    fn press_while_busy_is_ignored() {
        let (phase, fx) = run(&[(KeyDown, 0), (KeyUp, 900), (KeyDown, 1000)]);
        assert_eq!(phase, Phase::Transcribing);
        assert_eq!(fx.len(), 4);
        let (phase, _) = run(&[
            (KeyDown, 0),
            (KeyUp, 900),
            (Transcribed, 950),
            (KeyDown, 960),
        ]);
        assert_eq!(phase, Phase::Injecting);
    }

    #[test]
    fn injected_returns_to_idle() {
        let (phase, _) = run(&[
            (KeyDown, 0),
            (KeyUp, 900),
            (Transcribed, 950),
            (Injected, 999),
        ]);
        assert_eq!(phase, Phase::Idle);
    }

    #[test]
    fn failure_returns_to_idle() {
        assert_eq!(
            run(&[(KeyDown, 0), (KeyUp, 900), (Failed, 950)]).0,
            Phase::Idle
        );
        let (phase, fx) = run(&[(KeyDown, 0), (Failed, 5)]);
        assert_eq!(phase, Phase::Idle);
        assert_eq!(fx[2..], [DiscardCapture, ReleaseEscape]);
    }

    #[test]
    fn pause_blocks_recording() {
        let (phase, fx) = run(&[(TogglePause, 0), (KeyDown, 1), (KeyUp, 2)]);
        assert_eq!(phase, Phase::Paused);
        assert!(fx.is_empty());
        assert_eq!(run(&[(TogglePause, 0), (TogglePause, 1)]).0, Phase::Idle);
    }

    #[test]
    fn pause_while_recording_discards() {
        let (phase, fx) = run(&[(KeyDown, 0), (TogglePause, 100)]);
        assert_eq!(phase, Phase::Paused);
        assert_eq!(fx[2..], [DiscardCapture, ReleaseEscape]);
    }
}
