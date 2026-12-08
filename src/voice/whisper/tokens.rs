//! Whisper's vocabulary from its `tokenizer.json`, read to turn tokens
//! back into text, to find the special tokens and to encode the prompt:
//! GPT-2 byte-level BPE, where each character of a token stands for one
//! byte.

use std::collections::HashMap;

#[derive(serde::Deserialize)]
struct File {
    model: Model,
    added_tokens: Vec<Added>,
}

#[derive(serde::Deserialize)]
struct Model {
    vocab: HashMap<String, u32>,
    /// Pairs merged, most frequent first, each `"left right"`.
    merges: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Added {
    id: u32,
    content: String,
}

pub(super) struct Tokens {
    /// Each text token's bytes, by id.
    bytes: Vec<Vec<u8>>,
    pub(super) sot: u32,
    pub(super) eot: u32,
    pub(super) transcribe: u32,
    pub(super) no_timestamps: u32,
    pub(super) no_speech: u32,
    pub(super) english: u32,
    /// Starts the text said before, the prompt.
    pub(super) start_of_prev: u32,
    vocab: HashMap<String, u32>,
    /// Special tokens by their text (`<|es|>`).
    specials: HashMap<String, u32>,
    /// Each merge's rank, by its pair.
    ranks: HashMap<(String, String), usize>,
}

impl Tokens {
    pub(super) fn parse(json: &[u8]) -> Result<Self, String> {
        let file: File = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let byte_of = byte_decoder();
        let len = file
            .model
            .vocab
            .values()
            .max()
            .map_or(0, |&m| m as usize + 1);
        let ranks = file
            .model
            .merges
            .iter()
            .enumerate()
            .filter_map(|(rank, m)| {
                let (a, b) = m.split_once(' ')?;
                Some(((a.to_string(), b.to_string()), rank))
            })
            .collect();
        let mut bytes = vec![Vec::new(); len];
        for (token, &id) in &file.model.vocab {
            bytes[id as usize] = token
                .chars()
                .filter_map(|c| byte_of.get(&c).copied())
                .collect();
        }
        let special: HashMap<String, u32> = file
            .added_tokens
            .into_iter()
            .map(|a| (a.content, a.id))
            .collect();
        let id = |name: &str| {
            special
                .get(name)
                .copied()
                .ok_or_else(|| format!("no token {name}"))
        };
        let sot = id("<|startoftranscript|>")?;
        Ok(Self {
            sot,
            eot: id("<|endoftext|>")?,
            transcribe: id("<|transcribe|>")?,
            no_timestamps: id("<|notimestamps|>")?,
            no_speech: id("<|nospeech|>").or_else(|_| id("<|nocaptions|>"))?,
            english: id("<|en|>")?,
            start_of_prev: id("<|startofprev|>")?,
            bytes,
            vocab: file.model.vocab,
            specials: special,
            ranks,
        })
    }

    /// The special token written `name`.
    pub(super) fn special(&self, name: &str) -> Option<u32> {
        self.specials.get(name).copied()
    }

    /// The tokens of `text`.
    pub(super) fn encode(&self, text: &str) -> Vec<u32> {
        let char_of: HashMap<u8, char> = byte_decoder().into_iter().map(|(c, b)| (b, c)).collect();
        words(text)
            .flat_map(|word| {
                let symbols: Vec<String> = word
                    .bytes()
                    .filter_map(|b| char_of.get(&b).map(char::to_string))
                    .collect();
                self.merge(symbols)
            })
            .filter_map(|symbol| self.vocab.get(&symbol).copied())
            .collect()
    }

    /// Merges `symbols`' adjacent pairs, the lowest rank first, until none
    /// merge.
    fn merge(&self, mut symbols: Vec<String>) -> Vec<String> {
        loop {
            let best = symbols
                .windows(2)
                .enumerate()
                .filter_map(|(i, w)| {
                    let rank = self.ranks.get(&(w[0].clone(), w[1].clone()))?;
                    Some((*rank, i))
                })
                .min();
            let Some((_, i)) = best else {
                return symbols;
            };
            let right = symbols.remove(i + 1);
            symbols[i].push_str(&right);
        }
    }

    /// The text of `ids`, skipping special tokens.
    pub(super) fn decode(&self, ids: &[u32]) -> String {
        let bytes: Vec<u8> = ids
            .iter()
            .filter(|&&id| id < self.eot)
            .filter_map(|&id| self.bytes.get(id as usize))
            .flatten()
            .copied()
            .collect();
        String::from_utf8_lossy(&bytes).trim().to_string()
    }
}

/// `text` cut as GPT-2 cuts it before merging: runs of letters, of digits
/// or of other marks, each with the space before it.
// shortcut: no contractions ('s, 't) or runs of spaces, which only the
// fixed prompt meets; use GPT-2's full pattern for any other text.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let class = |c: char| {
        if c.is_alphabetic() {
            0
        } else if c.is_numeric() {
            1
        } else {
            2
        }
    };
    let mut start = 0;
    let mut cuts = Vec::new();
    let mut last = None;
    for (i, c) in text.char_indices() {
        if c == ' ' {
            cuts.push(i);
            last = None;
            continue;
        }
        if last.is_some_and(|l| l != class(c)) {
            cuts.push(i);
        }
        last = Some(class(c));
    }
    cuts.push(text.len());
    cuts.into_iter().filter_map(move |end| {
        let word = text.get(start..end)?;
        start = end;
        (!word.is_empty()).then_some(word)
    })
}

/// GPT-2's map from the printable characters tokens are written in back to
/// bytes: printable Latin-1 stands for itself, the rest for 256 and up.
fn byte_decoder() -> HashMap<char, u8> {
    let printable = |b: u8| matches!(b, b'!'..=b'~' | 0xA1..=0xAC | 0xAE..=0xFF);
    let mut shifted = 0u32;
    (0..=255u8)
        .map(|b| {
            let c = if printable(b) {
                char::from(b)
            } else {
                shifted += 1;
                char::from_u32(255 + shifted).unwrap_or(char::REPLACEMENT_CHARACTER)
            };
            (c, b)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Tokens {
        let json = r#"{
            "model": {
                "vocab": {"Hello": 0, "Ġworld": 1, "Ã©": 2, "Ċ": 3, "Ġ": 12, "w": 13,
                    "o": 14, "r": 15, "l": 16, "d": 17, "Ġw": 18, "or": 19, "Ġwor": 20,
                    "ld": 21, ".": 22, "2": 23},
                "merges": ["o r", "Ġ w", "Ġw or", "l d", "Ġwor ld"]
            },
            "added_tokens": [
                {"id": 4, "content": "<|endoftext|>"},
                {"id": 5, "content": "<|startoftranscript|>"},
                {"id": 6, "content": "<|en|>"},
                {"id": 7, "content": "<|de|>"},
                {"id": 8, "content": "<|translate|>"},
                {"id": 9, "content": "<|transcribe|>"},
                {"id": 10, "content": "<|nospeech|>"},
                {"id": 11, "content": "<|notimestamps|>"},
                {"id": 24, "content": "<|startofprev|>"}
            ]
        }"#;
        Tokens::parse(json.as_bytes()).expect("vocabulary")
    }

    #[test]
    fn bytes_come_back_as_utf8_and_specials_are_skipped() {
        let t = tiny();
        assert_eq!(t.decode(&[5, 6, 0, 1, 2, 4]), "Hello worldé");
        assert_eq!(t.decode(&[3, 0]), "Hello");
    }

    #[test]
    fn special_tokens_and_languages_are_found() {
        let t = tiny();
        assert_eq!(
            (t.sot, t.eot, t.transcribe, t.no_timestamps, t.no_speech),
            (5, 4, 9, 11, 10)
        );
        assert_eq!((t.english, t.start_of_prev), (6, 24));
        assert_eq!((t.special("<|de|>"), t.special("<|xx|>")), (Some(7), None));
    }

    #[test]
    fn text_is_encoded_by_merging_the_lowest_ranked_pairs() {
        let t = tiny();
        // or, Ġw, Ġwor, ld, then Ġworld; the mark and the digit apart.
        assert_eq!(t.encode(" world.2"), [1, 22, 23]);
        assert_eq!(t.encode(" wor"), [20]);
    }
}
