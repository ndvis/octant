//! Whisper's files (`models.rs`) downloaded once into the app's data folder
//! (`<storage>/models/whisper/<name>/`). A file is written as `.part` and
//! renamed only once its hash matches, so a file present is a whole one.
//! One download runs at a time, so a background one and a chosen one never
//! write the same file.

use super::models::{self, WEIGHTS};
use crate::voice::stt::WhisperSize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static DOWNLOADING: Mutex<()> = Mutex::new(());
/// Chosen downloads under way or waiting, per model: the background one
/// gives way to another model's (one of its own waits for it instead).
static FOREGROUND: [AtomicUsize; WhisperSize::ALL.len()] =
    [const { AtomicUsize::new(0) }; WhisperSize::ALL.len()];

/// The folder holding the model's files, downloading those missing, with
/// the share of the weights done; `cancelled` stops it.
pub(super) fn ensure(
    size: WhisperSize,
    progress: &dyn Fn(f32),
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let dir = folder(size)?;
    // A model on disk never waits for another one downloading.
    if on_disk(size, &dir) {
        return Ok(dir);
    }
    let chosen = &FOREGROUND[size as usize];
    chosen.fetch_add(1, Ordering::SeqCst);
    let result = download(size, &dir, progress, cancelled);
    chosen.fetch_sub(1, Ordering::SeqCst);
    result.map(|()| dir)
}

/// Downloads `size` quietly on its own thread, once per session, so
/// choosing it later starts at once; another model chosen to download stops
/// it (until the next session), and a failure is only logged.
pub(super) fn prefetch(size: WhisperSize) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let chosen = || {
            WhisperSize::ALL
                .iter()
                .any(|&s| s != size && FOREGROUND[s as usize].load(Ordering::SeqCst) > 0)
        };
        let result = folder(size).and_then(|dir| {
            if on_disk(size, &dir) {
                return Ok(());
            }
            download(size, &dir, &|_| {}, &chosen)
        });
        if let Err(e) = result {
            log::warn!("Whisper {} in the background: {e}", size.name());
        }
    });
}

/// `<storage>/models/<subdir>`: shared by Whisper and Phonon downloads.
pub(crate) fn models_dir(subdir: &str) -> Result<PathBuf, String> {
    Ok(eframe::storage_dir("Octant")
        .ok_or("no data folder")?
        .join("models")
        .join(subdir))
}

fn folder(size: WhisperSize) -> Result<PathBuf, String> {
    Ok(models_dir("whisper")?.join(size.name()))
}

fn on_disk(size: WhisperSize, dir: &Path) -> bool {
    models::files(size)
        .iter()
        .all(|(f, _)| dir.join(f).exists())
}

/// Downloads the files of `size` missing from `dir`, one download at a time.
fn download(
    size: WhisperSize,
    dir: &Path,
    progress: &dyn Fn(f32),
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let _one_at_a_time = DOWNLOADING.lock().unwrap_or_else(|p| p.into_inner());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut share = models::weights_progress(size, progress);
    let mut client = None;
    for (file, sha) in models::files(size) {
        let dest = dir.join(file);
        if dest.exists() {
            continue;
        }
        let http = match &client {
            Some(c) => c,
            None => client.insert(http_client()?),
        };
        let url = models::url(size, file);
        let mut done = 0u64;
        fetch_with(http, &url, &dest, sha, cancelled, |n| {
            done += n as u64;
            if file == WEIGHTS {
                share(done);
            }
        })?;
    }
    Ok(())
}

/// Blocking HTTP client for model downloads: no total timeout so large
/// weights finish, with connect timeout and TCP keepalive to fail fast on
/// dead connections.
pub(crate) fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .timeout(None)
        .tcp_keepalive(Some(std::time::Duration::from_secs(30)))
        .build()
        .map_err(|e| e.to_string())
}

/// Downloads `url` into `dest` through a `.part` file, kept only when its
/// SHA-256 is `sha256`; Phonon's files (`voice/tts/`) come this way too.
pub(crate) fn fetch_with(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    sha256: &str,
    cancelled: &dyn Fn() -> bool,
    mut progress: impl FnMut(usize),
) -> Result<(), String> {
    let mut body = client
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let part = dest.with_extension("part");
    let result = write_verified(&mut body, &part, sha256, cancelled, &mut progress)
        .map_err(|e| format!("{url}: {e}"))
        .and_then(|()| std::fs::rename(&part, dest).map_err(|e| e.to_string()));
    if result.is_err() {
        std::fs::remove_file(&part).ok();
    }
    result
}

/// Copies `body` into `part`, checking its SHA-256 against `sha256`.
fn write_verified(
    body: &mut impl Read,
    part: &Path,
    sha256: &str,
    cancelled: &dyn Fn() -> bool,
    progress: &mut impl FnMut(usize),
) -> Result<(), String> {
    let mut file = std::fs::File::create(part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if cancelled() {
            return Err("cancelled".to_string());
        }
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        progress(n);
    }
    let got = models::hex(&hasher.finalize());
    if got == sha256 {
        Ok(())
    } else {
        Err(format!("checksum {got}, expected {sha256}"))
    }
}

#[cfg(test)]
mod tests {
    use super::write_verified;
    use sha2::{Digest, Sha256};
    use std::io::Cursor;

    #[test]
    fn only_a_matching_download_is_accepted() {
        let dir = std::env::temp_dir().join(format!("octant-verify-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let part = dir.join("model.part");
        let body = b"weights".to_vec();
        let sha = super::models::hex(&Sha256::digest(&body));
        let (mut seen, never) = (0, &|| false);
        let ok = write_verified(&mut Cursor::new(&body), &part, &sha, never, &mut |n| {
            seen += n
        });
        assert_eq!((ok, seen), (Ok(()), body.len()));
        assert_eq!(std::fs::read(&part).expect("written"), body);
        let wrong = "0".repeat(64);
        let err = write_verified(&mut Cursor::new(&body), &part, &wrong, never, &mut |_| {});
        assert!(err.is_err_and(|e| e.contains("checksum")));
        let stopped = write_verified(&mut Cursor::new(&body), &part, &sha, &|| true, &mut |_| {});
        assert!(stopped.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
