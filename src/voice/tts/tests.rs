use super::voices::VOICES;
use std::sync::atomic::Ordering::Release;

/// Downloads the model (103 MB) and a catalog voice into the data folder
/// and says a word in each voice.
#[test]
#[ignore = "downloads the model"]
fn the_model_speaks() {
    let mut synth = super::load(&|| false).expect("model loads");
    assert_eq!(synth.sample_rate(), 24_000);
    let shared = super::Shared::default();
    for voice in [None, VOICES.first()] {
        let options = super::options(&mut synth, voice, &shared).expect("voice");
        let pcm = synth.say_with("Hello.", &options).expect("speech");
        assert!(pcm.len() > 2_400, "{voice:?}: {} samples", pcm.len());
    }
}

#[test]
fn only_making_or_playing_speech_mutes_the_microphone() {
    let (texts, _inbox) = std::sync::mpsc::channel();
    let speaker = super::Speaker {
        texts,
        shared: Default::default(),
    };
    speaker.say("Hello.", None);
    speaker.shared.preparing.store(true, Release);
    assert!(!speaker.is_speaking(), "downloading or loading");
    speaker.shared.preparing.store(false, Release);
    assert!(speaker.is_speaking(), "a text waiting to be spoken");
    speaker.shared.pending.store(0, Release);
    assert!(!speaker.is_speaking(), "nothing pending or playing");
    speaker.shared.playing.store(true, Release);
    assert!(speaker.is_speaking(), "queued audio still playing");
    speaker.shared.ended.store(true, Release);
    assert!(!speaker.is_speaking(), "output device lost");
}

#[test]
fn every_voice_has_a_file_and_a_sha256() {
    for voice in VOICES {
        assert_eq!(voice.id.len(), 16, "{}", voice.name);
        assert_eq!(voice.sha256.len(), 64, "{}", voice.name);
        assert!(voice.label.starts_with(voice.name), "{}", voice.label);
    }
}
