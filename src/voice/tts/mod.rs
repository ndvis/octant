//! Text to speech on the desktop: Gradium's Phonon 31m (English) through
//! the `ptts` crate, on the Apple GPU when there is one, else the CPU. A
//! [`Speaker`] owns a thread that downloads and loads the model once, then
//! speaks each text it is given in turn, in the model's own voice or one of
//! the catalog's ([`voices`], each downloaded when first used), streaming
//! the audio to the default output device as it is made.

mod files;
mod playback;
#[cfg(test)]
mod tests;
pub mod voices;

use playback::{Playback, Queue};
use ptts::checkpoint::Checkpoint;
use ptts::preprocess::Lang;
use ptts::synth::{SpeechOptions, Synth};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use voices::Voice;

/// Seconds of silence queued after each text, so the microphone stays muted
/// until the room has stopped ringing.
const TAIL_SECONDS: f32 = 0.3;
/// Brief pause between lines of a multi-line answer for natural cadence.
const LINE_PAUSE_SECONDS: f32 = 0.22;
/// How often the worker checks whether queued audio has finished playing so
/// it can pause the output stream while idle.
const IDLE_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// What the speaker's thread and the voice bar share.
#[derive(Default)]
struct Shared {
    /// Downloading or loading the model.
    preparing: AtomicBool,
    /// Texts given and not yet made into audio.
    pending: AtomicUsize,
    /// Whether `audio` still has unplayed samples (read by the UI without
    /// locking the real-time audio mutex).
    playing: AtomicBool,
    /// Audio made and not yet played, at the output device's rate.
    audio: Queue,
    /// The speaker is done: the model failed to load, the output device was
    /// lost, or the speaker was dropped.
    ended: AtomicBool,
    /// The speaker was dropped: stop downloading or speaking.
    stopped: AtomicBool,
    /// Bumped by [`Speaker::stop`], under the `audio` lock: texts given and
    /// audio made before it are dropped.
    generation: AtomicU64,
}

/// A text, the voice to speak it in (`None`: the model's own) and the
/// generation it was given in.
type Request = (String, Option<&'static Voice>, u64);

pub struct Speaker {
    texts: Sender<Request>,
    shared: Arc<Shared>,
}

impl Speaker {
    /// Starts getting the model ready on its own thread.
    pub fn start() -> Self {
        let (texts, inbox) = channel();
        let shared = Arc::new(Shared::default());
        let theirs = Arc::clone(&shared);
        std::thread::spawn(move || run(&inbox, &theirs));
        Self { texts, shared }
    }

    /// Speaks `text` in `voice` (`None`: the model's own) once the texts
    /// before it are spoken.
    pub fn say(&self, text: &str, voice: Option<&'static Voice>) {
        // Counted before sending, so the thread never takes it below zero.
        self.shared.pending.fetch_add(1, Ordering::SeqCst);
        let generation = self.shared.generation.load(Ordering::Acquire);
        if self
            .texts
            .send((text.to_string(), voice, generation))
            .is_err()
        {
            self.shared.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Stops the speech under way and drops the texts waiting; the model
    /// stays loaded for the next one.
    pub fn stop(&self) {
        let audio = &mut *self.shared.audio.lock().unwrap_or_else(|p| p.into_inner());
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
        audio.clear();
        self.shared.playing.store(false, Ordering::Release);
    }

    pub fn is_preparing(&self) -> bool {
        self.shared.preparing.load(Ordering::Acquire)
    }

    /// A text is being made into audio or played: the microphone should
    /// not hear it. Not while the model or a voice downloads or loads.
    pub fn is_speaking(&self) -> bool {
        let pending = self.shared.pending.load(Ordering::SeqCst) > 0;
        let playing = self.shared.playing.load(Ordering::Acquire);
        !self.has_ended() && !self.is_preparing() && (pending || playing)
    }

    /// The model failed to load or the output device was lost (already
    /// reported): nothing more will be spoken.
    pub fn has_ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
    }
}

/// The speaker's thread: loads the model, then speaks each text until the
/// speaker is dropped.
fn run(inbox: &Receiver<Request>, shared: &Arc<Shared>) {
    if let Err(e) = speak_all(inbox, shared)
        && !shared.stopped.load(Ordering::Acquire)
    {
        let title = crate::i18n::tr(crate::i18n::PlaybackKey::VoiceTtsFailed);
        crate::ui::toast::report(crate::ui::toast::Severity::Error, title, e);
    }
    shared.ended.store(true, Ordering::Release);
}

fn speak_all(inbox: &Receiver<Request>, shared: &Arc<Shared>) -> Result<(), String> {
    shared.preparing.store(true, Ordering::Release);
    let loaded = load(&|| shared.stopped.load(Ordering::Acquire));
    shared.preparing.store(false, Ordering::Release);
    let mut synth = loaded?;
    let rate = synth.sample_rate();
    let mut playback = Playback::open(rate, shared)?;
    let tail = vec![0.0; (f64::from(rate) * f64::from(TAIL_SECONDS)) as usize];
    let pause = vec![0.0; (f64::from(rate) * f64::from(LINE_PAUSE_SECONDS)) as usize];
    // Ends when the speaker is dropped or the output device is lost.
    while let Some((text, voice, generation)) = next_request(inbox, &mut playback, shared) {
        // A text given before a stop is not spoken.
        let spoken = if shared.generation.load(Ordering::Acquire) == generation {
            options(&mut synth, voice, shared).and_then(|options| {
                speak(&synth, &text, &options, &mut playback, &pause, generation)
            })
        } else {
            Ok(())
        };
        let stopped = shared.stopped.load(Ordering::Acquire);
        let ended = shared.ended.load(Ordering::Acquire);
        if let Err(e) = spoken {
            if !stopped {
                let title = crate::i18n::tr(crate::i18n::PlaybackKey::VoiceTtsFailed);
                crate::ui::toast::report(crate::ui::toast::Severity::Error, title, e);
            }
        } else if !stopped && !ended {
            playback.push(&tail, generation);
        }
        shared.pending.fetch_sub(1, Ordering::SeqCst);
        if stopped || ended {
            break;
        }
    }
    Ok(())
}

/// Waits for the next request, pausing the output stream once queued audio
/// has finished playing so the device can sleep while idle.
fn next_request(
    inbox: &Receiver<Request>,
    playback: &mut Playback,
    shared: &Shared,
) -> Option<Request> {
    use std::sync::mpsc::RecvTimeoutError;
    loop {
        if shared.stopped.load(Ordering::Acquire) || shared.ended.load(Ordering::Acquire) {
            return None;
        }
        if !playback.is_playing() {
            return inbox.recv().ok();
        }
        match inbox.recv_timeout(IDLE_POLL) {
            Ok(req) => return Some(req),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {
                if !shared.playing.load(Ordering::Acquire) {
                    playback.pause();
                }
            }
        }
    }
}

/// The options speaking in `voice`, registered with `synth` (its file
/// downloaded if needed) the first time.
fn options(
    synth: &mut Synth,
    voice: Option<&Voice>,
    shared: &Shared,
) -> Result<SpeechOptions, String> {
    let Some(voice) = voice else {
        return Ok(SpeechOptions::default());
    };
    if !synth.voices().iter().any(|v| v == voice.name) {
        shared.preparing.store(true, Ordering::Release);
        let file = files::voice(voice, &|| shared.stopped.load(Ordering::Acquire));
        shared.preparing.store(false, Ordering::Release);
        synth
            .add_voice_file(voice.name, &file?)
            .map_err(|e| e.to_string())?;
    }
    Ok(SpeechOptions::default().voice(voice.name))
}

/// Streams `text`'s audio to `playback` line by line (with `pause` silence
/// between lines for natural cadence) until the speaker is dropped or ends,
/// or a stop leaves `generation` behind.
fn speak(
    synth: &Synth,
    text: &str,
    options: &SpeechOptions,
    playback: &mut Playback,
    pause: &[f32],
    generation: u64,
) -> Result<(), String> {
    let mut first = true;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !first && !playback.push(pause, generation) {
            break;
        }
        first = false;
        let stream = synth.stream_with(line, options);
        for chunk in stream.map_err(|e| e.to_string())? {
            if !playback.push(&chunk.map_err(|e| e.to_string())?, generation) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The model, downloaded if needed, with its voice; `cancelled` stops the
/// download.
fn load(cancelled: &dyn Fn() -> bool) -> Result<Synth, String> {
    let dir = files::ensure(cancelled)?;
    let checkpoint = Checkpoint::open(&dir).map_err(|e| e.to_string())?;
    let mut synth = checkpoint
        .builder(Lang::En)
        .build()
        .map_err(|e| e.to_string())?;
    checkpoint.register_voices(&mut synth);
    Ok(synth)
}
