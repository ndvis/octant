//! Phonon 31m's files: Gradium's Hugging Face repository pinned to a commit,
//! every file checked by SHA-256, downloaded once into the app's data folder
//! (`<storage>/models/phonon/31m-en/`) as Whisper's are. Octant never hosts
//! or ships them.

use super::voices::Voice;
use crate::voice::whisper::download::{fetch_with, http_client, models_dir};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const REPO: &str = "gradium/phonon-31m-en";
/// The commit `ptts` 0.8.2 loads by default (`ptts::checkpoint::DEFAULT_MODEL`).
const REVISION: &str = "92741c5b07d085ff840e26fea8ce43110b87852f";
const VOICES_REPO: &str = "gradium/phonon-voices";
/// The commit `ptts` 0.8.2 reads voices from by default
/// (`ptts::voice_catalog::DEFAULT_VOICE_CATALOG`).
const VOICES_REVISION: &str = "da6c9ec0d47be8df5c87c730a3aa97187f3229c3";
/// One download at a time: a speaker started while a dropped one still
/// cancels its download would otherwise write the same `.part` file.
static DOWNLOADING: Mutex<()> = Mutex::new(());

/// The files `ptts::checkpoint::Checkpoint::open` reads, with their SHA-256.
/// The float weights (103 MB): the Apple GPU runs only these, the CPU too.
const FILES: [(&str, &str); 4] = [
    (
        "config.json",
        "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85",
    ),
    (
        "tokenizer.json",
        "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936",
    ),
    (
        "default-voice.safetensors",
        "dc537478eaadc1a5257fcda2e3501ab81e14c111a5d95a5838f350db2afd0f1a",
    ),
    (
        "model.safetensors",
        "8a04cf833cfe69b67c2ec968b2d31244655b9accc84ade9c0ebcc176f2074607",
    ),
];

/// The folder holding the model, downloading the files missing; `cancelled`
/// stops it.
pub(super) fn ensure(cancelled: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    let dir = models_dir("phonon")?.join("31m-en");
    if FILES.iter().all(|(file, _)| dir.join(file).exists()) {
        return Ok(dir);
    }
    download_missing(
        &dir,
        &FILES,
        |file| format!("https://huggingface.co/{REPO}/resolve/{REVISION}/{file}"),
        cancelled,
    )?;
    Ok(dir)
}

/// `voice`'s file, downloaded into `<storage>/models/phonon/voices/` if
/// needed; `cancelled` stops it.
pub(super) fn voice(voice: &Voice, cancelled: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    let dir = models_dir("phonon")?.join("voices");
    let file = format!("{}.safetensors", voice.id);
    let dest = dir.join(&file);
    if dest.exists() {
        return Ok(dest);
    }
    download_missing(
        &dir,
        &[(&file, voice.sha256)],
        |f| format!("https://huggingface.co/{VOICES_REPO}/resolve/{VOICES_REVISION}/voices/{f}"),
        cancelled,
    )?;
    Ok(dest)
}

/// Downloads each `(file, sha256)` missing from `dir`, serialized by
/// `DOWNLOADING` and reusing one HTTP client across files.
fn download_missing(
    dir: &Path,
    files: &[(&str, &str)],
    url_for: impl Fn(&str) -> String,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let _one_at_a_time = DOWNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut client = None;
    for &(file, sha) in files {
        let dest = dir.join(file);
        if dest.exists() {
            continue;
        }
        let http = match &client {
            Some(c) => c,
            None => client.insert(http_client()?),
        };
        let url = url_for(file);
        fetch_with(http, &url, &dest, sha, cancelled, |_| {})?;
    }
    Ok(())
}
