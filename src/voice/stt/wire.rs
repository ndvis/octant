//! What the app and the browser's voice worker say to each other, as text
//! (audio goes as a transferred `Float32Array`): commands to the worker and
//! [`SttEvent`]s back, each a one-letter kind and its payload.

use super::{Hints, SttEvent, WhisperSize};

/// The worker loads `size`, tells it `hints` and starts transcribing: the
/// model, the language and the prompt on lines of their own.
pub fn load(size: WhisperSize, hints: &Hints) -> String {
    format!("load:{}\n{}\n{}", size.name(), hints.language, hints.prompt)
}

/// The speaker stopped.
pub const FINISH: &str = "finish";

/// The worker's model reads `prompt` from now on.
pub fn prompt(prompt: &str) -> String {
    format!("prompt:{prompt}")
}

/// The prompt a `prompt` command sets.
pub fn prompted(command: &str) -> Option<&str> {
    command.strip_prefix("prompt:")
}

/// The worker is listening: its WASM starts after its script, so messages
/// sent before this one would find no handler.
pub const HELLO: &str = "hello";

/// The model and hints a `load` command names.
pub fn loaded(command: &str) -> Option<(WhisperSize, Hints)> {
    let mut lines = command.strip_prefix("load:")?.splitn(3, '\n');
    let name = lines.next()?;
    let size = WhisperSize::ALL.into_iter().find(|s| s.name() == name)?;
    let hints = Hints {
        language: lines.next()?.to_string(),
        prompt: lines.next()?.to_string(),
    };
    Some((size, hints))
}

pub fn encode(event: &SttEvent) -> String {
    match event {
        SttEvent::Partial(text) => format!("p{text}"),
        SttEvent::Final(text) => format!("f{text}"),
        SttEvent::Failed(e) => format!("e{e}"),
        SttEvent::Ready => "r".to_string(),
        SttEvent::Preparing(Some(done)) => format!("d{done}"),
        SttEvent::Preparing(None) => "l".to_string(),
    }
}

pub fn decode(message: &str) -> Option<SttEvent> {
    let mut chars = message.chars();
    let kind = chars.next()?;
    let rest = chars.as_str();
    Some(match kind {
        'p' => SttEvent::Partial(rest.to_string()),
        'f' => SttEvent::Final(rest.to_string()),
        'e' => SttEvent::Failed(rest.to_string()),
        'r' => SttEvent::Ready,
        'd' => SttEvent::Preparing(Some(rest.parse().ok()?)),
        'l' => SttEvent::Preparing(None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_survive_the_trip() {
        for event in [
            SttEvent::Partial("plot the 气温".into()),
            SttEvent::Final(String::new()),
            SttEvent::Failed("no network".into()),
            SttEvent::Ready,
            SttEvent::Preparing(Some(0.25)),
            SttEvent::Preparing(None),
        ] {
            assert_eq!(decode(&encode(&event)), Some(event));
        }
        assert_eq!(decode(""), None);
        assert_eq!(decode("x"), None);
    }

    #[test]
    fn load_names_the_model_and_its_hints() {
        let hints = Hints {
            language: "es".into(),
            prompt: "Abre. Dibuja.".into(),
        };
        for size in WhisperSize::ALL {
            assert_eq!(loaded(&load(size, &hints)), Some((size, hints.clone())));
        }
        assert_eq!(loaded("load:tiny"), None);
        assert_eq!(prompted(&prompt("Sst. Sss.")), Some("Sst. Sss."));
        assert_eq!(prompted(FINISH), None);
        assert_eq!(loaded("load:huge"), None);
        assert_eq!(loaded(FINISH), None);
    }
}
