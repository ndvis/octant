//! Local disk file [`RangeSource`] for desktop targets.

use std::fs::File;
#[cfg(not(unix))]
use std::io::{Read, Seek, SeekFrom};
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(not(unix))]
use std::sync::Mutex;

use super::{RangeError, RangeSource};

/// A local file read directly by offset (the OS page cache handles read-ahead).
/// Uses lock-free `pread` (`FileExt::read_exact_at`) on Unix and a `Mutex<File>` elsewhere.
pub struct FileSource {
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    file: Mutex<File>,
    len: u64,
}

impl FileSource {
    pub fn new(file: File) -> Result<Self, std::io::Error> {
        let len = file.metadata()?.len();
        Ok(Self {
            #[cfg(unix)]
            file,
            #[cfg(not(unix))]
            file: Mutex::new(file),
            len,
        })
    }
}

impl RangeSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), RangeError> {
        offset
            .checked_add(buf.len() as u64)
            .filter(|&e| e <= self.len)
            .ok_or_else(|| RangeError::new("Read past the end of the file"))?;
        if buf.is_empty() {
            return Ok(());
        }
        #[cfg(unix)]
        {
            self.file.read_exact_at(buf, offset)?;
        }
        #[cfg(not(unix))]
        {
            let mut guard = self.file.lock().unwrap_or_else(|p| p.into_inner());
            guard.seek(SeekFrom::Start(offset))?;
            guard.read_exact(buf)?;
        }
        Ok(())
    }
}
