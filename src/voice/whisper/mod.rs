//! OpenAI's Whisper on candle: the model from `candle-transformers`, our
//! own log-mel (`mel.rs`), vocabulary (`tokens.rs`) and greedy decoding in
//! the language it is told, after the prompt it is told ([`Hints`]). Loaded from the bytes
//! of its files (`models.rs`): on the desktop from its data folder, on the
//! Apple GPU when there is one; in the browser's voice worker on the CPU.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod download;
mod mel;
pub mod models;
mod network;
mod tokens;

pub use models::megabytes;

use crate::voice::stt::{Hints, WindowModel};
#[cfg(not(target_arch = "wasm32"))]
use crate::voice::stt::{Prep, SttEvent, WhisperSize};
use candle_core::{Device, IndexOp, Tensor};
use candle_transformers::models::whisper::{self as m, Config};
use tokens::Tokens;

pub struct Whisper {
    model: network::Network,
    tokens: Tokens,
    mel: mel::Mel,
    /// `-inf` for tokens never written: the config's and every special
    /// token but the end of text.
    suppress: Tensor,
    /// What the decoder reads before the text: the prompt, then the start
    /// of the transcript in the language told ([`Whisper::set_hints`]).
    start: Vec<u32>,
    /// The language token transcripts start with.
    language: u32,
    device: Device,
}

/// Downloads `size` if needed and loads it; what [`crate::voice::stt`]
/// runs on the provider's thread. Once tiny (the default) is ready, base is
/// downloaded in the background for computers that run it well.
#[cfg(not(target_arch = "wasm32"))]
pub fn prepare(size: WhisperSize, hints: &Hints, prep: &Prep) -> Result<Whisper, String> {
    prep.report(SttEvent::Preparing(Some(0.0)));
    let progress = |done| prep.report(SttEvent::Preparing(Some(done)));
    let dir = download::ensure(size, &progress, &|| prep.cancelled())?;
    prep.report(SttEvent::Preparing(None));
    let read = |file: &str| std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"));
    let mut model = Whisper::from_bytes(
        &read("config.json")?,
        &read("tokenizer.json")?,
        read(models::WEIGHTS)?,
    )?;
    model.set_hints(hints);
    if size == WhisperSize::Tiny {
        download::prefetch(WhisperSize::Base);
    }
    Ok(model)
}

/// The Apple GPU when there is one, else the CPU.
fn device() -> Device {
    #[cfg(target_os = "macos")]
    if let Ok(metal) = Device::new_metal(0) {
        return metal;
    }
    Device::Cpu
}

impl Whisper {
    /// The model from the bytes of its `config.json`, `tokenizer.json` and
    /// weights.
    pub fn from_bytes(config: &[u8], tokenizer: &[u8], weights: Vec<u8>) -> Result<Self, String> {
        let device = device();
        let quantize = device.is_cpu();
        Self::build(config, tokenizer, weights, device, quantize)
    }

    fn build(
        config: &[u8],
        tokenizer: &[u8],
        weights: Vec<u8>,
        device: Device,
        quantize: bool,
    ) -> Result<Self, String> {
        let config: Config = serde_json::from_slice(config).map_err(|e| e.to_string())?;
        let tokens = Tokens::parse(tokenizer)?;
        let language = tokens.english;
        let start = vec![
            tokens.sot,
            language,
            tokens.transcribe,
            tokens.no_timestamps,
        ];
        let suppress: Vec<f32> = (0..config.vocab_size as u32)
            .map(|id| {
                if id > tokens.eot || config.suppress_tokens.contains(&id) {
                    f32::NEG_INFINITY
                } else {
                    0.0
                }
            })
            .collect();
        let suppress = Tensor::new(suppress.as_slice(), &device).map_err(|e| e.to_string())?;
        // The log-mel is quicker on the CPU than as many small GPU calls.
        let mel = mel::Mel::new(config.num_mel_bins, &Device::Cpu).map_err(|e| e.to_string())?;
        let model = network::Network::load_as(config, weights, &device, quantize)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            model,
            tokens,
            mel,
            suppress,
            start,
            language,
            device,
        })
    }

    /// Transcribes in `hints.language` (English if Whisper has no such
    /// language) after `hints.prompt`.
    pub fn set_hints(&mut self, hints: &Hints) {
        let t = &self.tokens;
        self.language = t
            .special(&format!("<|{}|>", hints.language))
            .unwrap_or(t.english);
        self.set_prompt(&hints.prompt);
    }

    /// Reads `prompt` as said before each utterance, its first tokens when
    /// long.
    // shortcut: candle's decoder caches only cross-attention, so every
    // decoding step reads the prompt again (tiny on the CPU, 3.5 s of
    // speech: 750 ms bare, 930 ms with the 76-token prompt, 1.2 s with 170);
    // add a self-attention cache if the browser's partials suffer.
    fn set_prompt(&mut self, prompt: &str) {
        let t = &self.tokens;
        let mut prompt = t.encode(prompt);
        // At most half the decoder's room, as OpenAI's; its start kept, as
        // the prompt puts what matters most first.
        prompt.truncate(self.model.config().max_target_positions / 2 - 1);
        let previous = (!prompt.is_empty()).then_some(t.start_of_prev);
        self.start = previous
            .into_iter()
            .chain(prompt)
            .chain([t.sot, self.language, t.transcribe, t.no_timestamps])
            .collect();
    }

    /// The decoder's scores for the token after `ids`.
    fn next_logits(
        &mut self,
        ids: &[u32],
        features: &Tensor,
        first: bool,
    ) -> candle_core::Result<(Tensor, Tensor)> {
        let input = Tensor::new(ids, &self.device)?.unsqueeze(0)?;
        let ys = self.model.decode(&input, features, first)?;
        let (_, len, _) = ys.dims3()?;
        let last = self
            .model
            .final_linear(&ys.i((..1, len - 1..))?)?
            .i(0)?
            .i(0)?;
        Ok((ys, last))
    }

    fn run(&mut self, audio: &[f32]) -> candle_core::Result<String> {
        let features = self
            .model
            .encode(&self.mel.input(audio)?.to_device(&self.device)?)?;
        let mut ids = self.start.clone();
        let (prompt, eot, no_speech_token) = (ids.len(), self.tokens.eot, self.tokens.no_speech);
        // Where the transcript starts, after the text said before.
        let sot = prompt - 4;
        let max_tokens = self.model.config().max_target_positions;
        // As OpenAI's: half the decoder's room for the text, whatever the
        // prompt took (at most the other half).
        let budget = max_tokens.saturating_sub(prompt).min(max_tokens / 2);
        for i in 0..budget {
            let (ys, logits) = self.next_logits(&ids, &features, i == 0)?;
            if i == 0 {
                // The chance of no speech is read where the text would start.
                let first = self
                    .model
                    .final_linear(&ys.i((..1, sot..=sot))?)?
                    .i(0)?
                    .i(0)?;
                let no_speech = candle_nn::ops::softmax(&first, 0)?
                    .i(no_speech_token as usize)?
                    .to_scalar::<f32>()? as f64;
                // Not OpenAI's `&& avg_logprob < LOGPROB_THRESHOLD`: on silence
                // the prompt's list of words makes Whisper repeat "dot." with
                // confidence, so the chance of no speech decides alone.
                if no_speech > m::NO_SPEECH_THRESHOLD {
                    return Ok(String::new());
                }
            }
            let logits = logits.broadcast_add(&self.suppress)?;
            let next = logits.argmax(0)?.to_scalar::<u32>()?;
            if next == eot {
                break;
            }
            ids.push(next);
        }
        Ok(self.tokens.decode(&ids[prompt..]))
    }
}

impl WindowModel for Whisper {
    fn transcribe(&mut self, audio: &[f32]) -> Result<String, String> {
        self.run(audio).map_err(|e| e.to_string())
    }

    fn set_prompt(&mut self, prompt: &str) {
        Whisper::set_prompt(self, prompt);
    }
}

#[cfg(test)]
mod tests;
