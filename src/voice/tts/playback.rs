//! Speech out of the default output device: Phonon's mono samples, stretched
//! to the device's rate by linear interpolation, wait in a queue the
//! device's callback reads, the same sample on every channel. A device lost
//! for good (unplugged) ends the speaker, so the queue it no longer empties
//! never keeps the microphone muted; the next text opens the new default.
// shortcut: linear interpolation, not a proper low-pass; use a windowed sinc
// if the voice sounds harsh on some device rate.

use super::Shared;
use crate::i18n::PlaybackKey;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

pub(super) type Queue = Arc<Mutex<VecDeque<f32>>>;

/// Shrink the empty queue's backing allocation when a long utterance left it
/// much larger than a few seconds of audio.
const MAX_IDLE_CAPACITY: usize = 48_000 * 4;

pub(super) struct Playback {
    stream: cpal::Stream,
    shared: Arc<Shared>,
    stretch: Stretch,
    /// Resampled chunk built outside the real-time audio mutex.
    scratch: Vec<f32>,
    /// Whether the output stream is currently running (paused when idle).
    active: bool,
}

impl Playback {
    /// Opens the default output device for `rate` Hz mono, read from the
    /// speaker's queue; starts paused until the first audio is queued.
    pub(super) fn open(rate: u32, shared: &Arc<Shared>) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| "no output device".to_string())?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, shared),
            SampleFormat::I16 => build::<i16>(&device, config, shared),
            SampleFormat::I32 => build::<i32>(&device, config, shared),
            SampleFormat::U16 => build::<u16>(&device, config, shared),
            other => return Err(format!("unsupported sample format {other}")),
        }
        .map_err(|e| e.to_string())?;
        Ok(Self {
            stream,
            shared: Arc::clone(shared),
            stretch: Stretch::new(rate, config.sample_rate),
            scratch: Vec::new(),
            active: false,
        })
    }

    /// Whether the output stream is currently running.
    pub(super) fn is_playing(&self) -> bool {
        self.active
    }

    /// Pauses the output stream while idle so the audio device can sleep.
    pub(super) fn pause(&mut self) {
        if self.active {
            if let Err(e) = self.stream.pause() {
                log::warn!("speech output pause: {e}");
            } else {
                self.active = false;
            }
        }
    }

    /// Queues `pcm` to play after what is queued, resampling outside the
    /// real-time audio lock; false, queuing nothing, once the speaker was
    /// dropped or ended or a stop left `generation` behind (checked under
    /// the lock [`super::Speaker::stop`] clears the queue in).
    pub(super) fn push(&mut self, pcm: &[f32], generation: u64) -> bool {
        self.scratch.clear();
        self.stretch.push(pcm, &mut self.scratch);
        {
            let queue = &mut *self.shared.audio.lock().unwrap_or_else(|p| p.into_inner());
            let shared = &self.shared;
            if shared.stopped.load(Ordering::Acquire)
                || shared.ended.load(Ordering::Acquire)
                || shared.generation.load(Ordering::Acquire) != generation
            {
                return false;
            }
            if self.scratch.is_empty() {
                return true;
            }
            if queue.is_empty() && queue.capacity() > MAX_IDLE_CAPACITY {
                queue.shrink_to(MAX_IDLE_CAPACITY);
            }
            queue.reserve(self.scratch.len());
            queue.extend(self.scratch.iter().copied());
            self.shared.playing.store(true, Ordering::Release);
        }
        if !self.active {
            if let Err(e) = self.stream.play() {
                let audio = &mut *self.shared.audio.lock().unwrap_or_else(|p| p.into_inner());
                audio.clear();
                self.shared.playing.store(false, Ordering::Release);
                crate::voice::capture::handle_stream_error(
                    &e,
                    &self.shared.ended,
                    PlaybackKey::VoiceTtsFailed,
                    "speech output play",
                );
            } else {
                self.active = true;
            }
        }
        true
    }
}

/// An output stream writing each queued sample to every channel of a frame,
/// silence once the queue is empty.
fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels.max(1));
    let playback_shared = Arc::clone(shared);
    let err_shared = Arc::clone(shared);
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let mut queue = playback_shared
                .audio
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            for frame in data.chunks_mut(channels) {
                let sample = T::from_sample(queue.pop_front().unwrap_or(0.0));
                frame.fill(sample);
            }
            if queue.is_empty() {
                playback_shared.playing.store(false, Ordering::Release);
            }
        },
        move |err| {
            if crate::voice::capture::handle_stream_error(
                &err,
                &err_shared.ended,
                PlaybackKey::VoiceTtsFailed,
                "speech output stream",
            ) {
                let audio = &mut *err_shared.audio.lock().unwrap_or_else(|p| p.into_inner());
                audio.clear();
                err_shared.playing.store(false, Ordering::Release);
            }
        },
        None,
    )
}

/// Samples at one rate to another, by linear interpolation across the
/// pieces they come in.
struct Stretch {
    /// Input samples per output sample.
    step: f64,
    /// Where the next output sample falls, counted from `last` (at 0).
    pos: f64,
    /// The previous piece's last sample.
    last: f32,
}

impl Stretch {
    fn new(from: u32, to: u32) -> Self {
        Self {
            step: f64::from(from.max(1)) / f64::from(to.max(1)),
            pos: 0.0,
            last: 0.0,
        }
    }

    /// Appends to `out` the output samples `input` completes.
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        let (len, last) = (input.len() as f64, self.last);
        let needed = ((len - self.pos).max(0.0) / self.step).ceil() as usize;
        out.reserve(needed);
        // Sample `i` of `last` followed by `input`.
        let at = |i: usize| match i.checked_sub(1) {
            None => last,
            Some(i) => input.get(i).copied().unwrap_or(0.0),
        };
        while self.pos < len {
            let floor = self.pos.floor();
            let i = floor as usize;
            let (a, b) = (at(i), at(i + 1));
            out.push(a + (b - a) * (self.pos - floor) as f32);
            self.pos += self.step;
        }
        self.pos -= len;
        if let Some(&last) = input.last() {
            self.last = last;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Stretch;

    #[test]
    fn doubling_the_rate_interpolates_across_pieces() {
        let mut stretch = Stretch::new(24_000, 48_000);
        let mut out = Vec::new();
        stretch.push(&[1.0, 3.0], &mut out);
        stretch.push(&[5.0], &mut out);
        assert_eq!(out, vec![0.0, 0.5, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn same_rate_passes_samples_through_one_late() {
        let mut stretch = Stretch::new(48_000, 48_000);
        let mut out = Vec::new();
        stretch.push(&[1.0, 2.0, 3.0], &mut out);
        assert_eq!(out, vec![0.0, 1.0, 2.0]);
    }
}
