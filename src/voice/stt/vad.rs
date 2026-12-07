//! Adaptive voice activity detector for 16 kHz mono 10 ms frames: tracks the
//! room's noise floor (dropping fast during silence, rising slowly during
//! steady hum/fans) and rejects high-frequency hiss via zero-crossing rate.
//! Zero heap allocations.

/// Minimum RMS to count as speech even in a dead-quiet room (~-42 dBFS).
const MIN_SPEECH_RMS: f32 = 0.008;
/// Frame RMS must exceed `noise_rms * SNR_MULT` to count as speech.
const SNR_MULT: f32 = 2.5;
/// Noise floor adaptation rates per 10 ms frame: fast drop, slow rise so
/// steady fans are absorbed while speech bursts are not.
const NOISE_FALL: f32 = 0.15;
const NOISE_RISE: f32 = 0.004;
/// Rise rate while a frame reads as speech: slow enough that a sentence barely
/// moves the floor, fast enough that a fan switched on mid-session is absorbed
/// within seconds instead of reading as endless speech.
const NOISE_RISE_IN_SPEECH: f32 = NOISE_RISE / 2.0;
/// Upper bound on the tracked noise floor so loud speech never locks out VAD.
const MAX_NOISE_RMS: f32 = 0.08;
/// Above this zero-crossing rate (~3.6 kHz at 16 kHz), energy is hiss/static.
const MAX_SPEECH_ZCR: f32 = 0.45;
/// Consecutive silent frames kept active after speech to bridge plosives.
const HANGOVER_FRAMES: u8 = 8;

/// Classification of one 10 ms frame by [`Vad`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameKind {
    /// Active speech above the adaptive threshold.
    Speech,
    /// Brief post-speech hangover bridging plosives without inflating speech duration.
    Hangover,
    /// Silence or background noise.
    Quiet,
}

/// Adaptive per-frame voice activity detector.
#[derive(Debug, Clone, Default)]
pub(super) struct Vad {
    noise_rms: f32,
    initialized: bool,
    hangover: u8,
    prev_sample: f32,
}

impl Vad {
    /// Classifies one frame as speech, hangover, or quiet/noise, updating the
    /// adaptive noise floor.
    pub(super) fn classify(&mut self, frame: &[f32]) -> FrameKind {
        if frame.is_empty() {
            return FrameKind::Quiet;
        }
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        let zcr = self.zero_crossing_rate(frame);

        if !self.initialized {
            // Cap initial floor at MIN_SPEECH_RMS so opening the mic mid-word
            // still triggers immediately while steady quiet hum is absorbed.
            self.noise_rms = rms.min(MIN_SPEECH_RMS);
            self.initialized = true;
        }

        let threshold = (self.noise_rms * SNR_MULT).max(MIN_SPEECH_RMS);
        let raw_speech = rms > threshold && zcr <= MAX_SPEECH_ZCR;

        // Update noise floor: fast downward, slow upward, slower still in speech.
        if rms < self.noise_rms {
            self.noise_rms += NOISE_FALL * (rms - self.noise_rms);
        } else {
            let rise = if raw_speech {
                NOISE_RISE_IN_SPEECH
            } else {
                NOISE_RISE
            };
            self.noise_rms = (self.noise_rms + rise * (rms - self.noise_rms)).min(MAX_NOISE_RMS);
        }

        if raw_speech {
            self.hangover = HANGOVER_FRAMES;
            FrameKind::Speech
        } else if self.hangover > 0 {
            self.hangover -= 1;
            FrameKind::Hangover
        } else {
            FrameKind::Quiet
        }
    }

    /// Resets hangover between utterances while keeping the learned noise floor.
    pub(super) fn reset_utterance(&mut self) {
        self.hangover = 0;
    }

    fn zero_crossing_rate(&mut self, frame: &[f32]) -> f32 {
        let mut crossings = 0usize;
        let mut prev = self.prev_sample;
        for &s in frame {
            if (prev >= 0.0 && s < 0.0) || (prev < 0.0 && s >= 0.0) {
                crossings += 1;
            }
            prev = s;
        }
        self.prev_sample = prev;
        crossings as f32 / frame.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::stt::SAMPLE_RATE;

    const FRAME: usize = SAMPLE_RATE as usize / 100;

    #[test]
    fn silence_stays_quiet_and_speech_triggers() {
        let mut vad = Vad::default();
        assert_eq!(vad.classify(&[0.0; FRAME]), FrameKind::Quiet);
        assert_eq!(vad.classify(&[0.2; FRAME]), FrameKind::Speech);
    }

    #[test]
    fn opening_mic_mid_word_still_triggers_speech() {
        let mut vad = Vad::default();
        assert_eq!(vad.classify(&[0.10; FRAME]), FrameKind::Speech);
    }

    #[test]
    fn steady_fan_noise_is_absorbed_without_blocking_speech() {
        let mut vad = Vad::default();
        let fan = [0.02; FRAME];
        for _ in 0..300 {
            assert_eq!(vad.classify(&fan), FrameKind::Quiet);
        }
        assert_eq!(vad.classify(&[0.25; FRAME]), FrameKind::Speech);
    }

    #[test]
    fn a_fan_switched_on_mid_session_is_absorbed() {
        let mut vad = Vad::default();
        for _ in 0..100 {
            vad.classify(&[0.002; FRAME]);
        }
        let fan = [0.03; FRAME];
        assert_eq!(vad.classify(&fan), FrameKind::Speech);
        // After about 2.3 s the fan is background, and speech over it still counts.
        let quiet_after = (0..500).position(|_| vad.classify(&fan) == FrameKind::Quiet);
        assert_eq!(quiet_after, Some(228));
        assert_eq!(vad.classify(&[0.25; FRAME]), FrameKind::Speech);
    }

    #[test]
    fn high_frequency_hiss_is_rejected() {
        let mut vad = Vad::default();
        assert_eq!(vad.classify(&[0.0; FRAME]), FrameKind::Quiet);
        let mut hiss = [0.0; FRAME];
        for (i, s) in hiss.iter_mut().enumerate() {
            *s = if i % 2 == 0 { 0.1 } else { -0.1 };
        }
        assert_eq!(vad.classify(&hiss), FrameKind::Quiet);
    }

    #[test]
    fn hangover_bridges_brief_pauses() {
        let mut vad = Vad::default();
        assert_eq!(vad.classify(&[0.0; FRAME]), FrameKind::Quiet);
        assert_eq!(vad.classify(&[0.2; FRAME]), FrameKind::Speech);
        for _ in 0..HANGOVER_FRAMES {
            assert_eq!(vad.classify(&[0.0; FRAME]), FrameKind::Hangover);
        }
        assert_eq!(vad.classify(&[0.0; FRAME]), FrameKind::Quiet);
    }
}
