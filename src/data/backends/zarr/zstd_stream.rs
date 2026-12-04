//! Pure-Rust incremental Zstd stream and exact-buffer decompression helpers
//! backing the WebAssembly `zstd_shim` C API.

use std::io::{self, Read};

use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

pub(super) const ZSTD_ERR: usize = (-(1isize)) as usize;

/// Incremental Zstd stream decoder backed by `ruzstd::FrameDecoder`.
/// Buffers incoming bytes and only feeds `FrameDecoder` once a complete
/// frame header or block is available, handling arbitrary chunk boundaries,
/// concatenated frames, and RFC 8878 §3.1.2 skippable frames.
pub(super) struct StreamState {
    decoder: FrameDecoder,
    frame_started: bool,
    has_checksum: bool,
    input: Vec<u8>,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            decoder: FrameDecoder::new(),
            frame_started: false,
            has_checksum: false,
            input: Vec::new(),
        }
    }
}

impl StreamState {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn reset(&mut self) {
        self.decoder = FrameDecoder::new();
        self.frame_started = false;
        self.has_checksum = false;
        self.input.clear();
    }

    /// Feeds `src` and writes decoded bytes into `dst`.
    /// Returns `Ok((written, done))` where `done` is `true` only once the
    /// current frame has finished, its output is drained, and no buffered
    /// trailing frame bytes remain.
    pub(super) fn step(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(usize, bool), ()> {
        if !src.is_empty() {
            self.input.extend_from_slice(src);
        }

        loop {
            if !self.frame_started {
                if !self.skip_skippable_frames() {
                    return Ok((0, false));
                }
                if !frame_header_ready(&self.input) {
                    return Ok((0, false));
                }
                let mut slice: &[u8] = &self.input;
                self.decoder.reset(&mut slice).map_err(|_| ())?;
                let consumed = self.input.len() - slice.len();
                self.has_checksum = self.input.get(4).is_some_and(|&fhd| (fhd & 0x04) != 0);
                self.input.drain(..consumed);
                self.frame_started = true;
            }

            if self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                while !self.decoder.is_finished()
                    && next_block_ready(&self.input, self.has_checksum)
                {
                    let mut slice: &[u8] = &self.input;
                    self.decoder
                        .decode_blocks(&mut slice, BlockDecodingStrategy::UptoBlocks(1))
                        .map_err(|_| ())?;
                    let consumed = self.input.len() - slice.len();
                    self.input.drain(..consumed);
                    if self.decoder.can_collect() > 0 {
                        break;
                    }
                }
            }

            let written = if dst.is_empty() || self.decoder.can_collect() == 0 {
                0
            } else {
                self.decoder.read(dst).map_err(|_| ())?
            };

            let frame_done = self.decoder.is_finished() && self.decoder.can_collect() == 0;
            if frame_done {
                self.frame_started = false;
                self.has_checksum = false;
                self.skip_skippable_frames();
                // Advance immediately into the next buffered frame if an empty frame
                // produced 0 bytes, so callers don't stall on `(0, false)`.
                if written == 0 && !self.input.is_empty() {
                    continue;
                }
            }
            // Only signal frame completion (`0`) once no buffered trailing bytes remain,
            // so callers never drop concatenated frames already consumed from `in_buf`.
            return Ok((written, frame_done && self.input.is_empty()));
        }
    }

    /// Consumes any complete RFC 8878 §3.1.2 skippable frames at the front of `self.input`.
    /// Returns `false` if an incomplete skippable frame needs more input bytes.
    fn skip_skippable_frames(&mut self) -> bool {
        loop {
            match skippable_frame_len(&self.input) {
                Skippable::None => return true,
                Skippable::Incomplete => return false,
                Skippable::Complete(len) => {
                    self.input.drain(..len);
                }
            }
        }
    }
}

enum Skippable {
    None,
    Incomplete,
    Complete(usize),
}

fn skippable_frame_len(buf: &[u8]) -> Skippable {
    let Some(magic_bytes) = buf.get(..4) else {
        return Skippable::None;
    };
    let magic = u32::from_le_bytes([
        magic_bytes[0],
        magic_bytes[1],
        magic_bytes[2],
        magic_bytes[3],
    ]);
    if !(0x184D_2A50..=0x184D_2A5F).contains(&magic) {
        return Skippable::None;
    }
    let Some(len_bytes) = buf.get(4..8) else {
        return Skippable::Incomplete;
    };
    let payload = u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]);
    let Some(total) = usize::try_from(payload).ok().and_then(|n| n.checked_add(8)) else {
        return Skippable::Incomplete;
    };
    if buf.len() >= total {
        Skippable::Complete(total)
    } else {
        Skippable::Incomplete
    }
}

/// Returns true when `buf` holds a complete Zstd frame header (RFC 8878 §3.1.1.1).
fn frame_header_ready(buf: &[u8]) -> bool {
    if buf.len() < 5 {
        return false;
    }
    // Not a standard Zstd frame magic: let FrameDecoder report the error immediately.
    if buf[..4] != [0x28, 0xB5, 0x2F, 0xFD] {
        return true;
    }
    let fhd = buf[4];
    let single_segment = (fhd & 0x20) != 0;
    let dict_id_flag = fhd & 0x03;
    let fcs_flag = (fhd >> 6) & 0x03;
    let window_bytes: usize = if single_segment { 0 } else { 1 };
    let dict_bytes: usize = match dict_id_flag {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 4,
    };
    let fcs_bytes: usize = match (fcs_flag, single_segment) {
        (0, false) => 0,
        (0, true) => 1,
        (1, _) => 2,
        (2, _) => 4,
        _ => 8,
    };
    buf.len() >= 5 + window_bytes + dict_bytes + fcs_bytes
}

/// Returns true when `buf` holds the complete next Zstd block (RFC 8878 §3.1.1.2).
fn next_block_ready(buf: &[u8], has_checksum: bool) -> bool {
    let Some(hdr_bytes) = buf.get(..3) else {
        return false;
    };
    let hdr =
        u32::from(hdr_bytes[0]) | (u32::from(hdr_bytes[1]) << 8) | (u32::from(hdr_bytes[2]) << 16);
    let last_block = (hdr & 1) != 0;
    let block_type = (hdr >> 1) & 3;
    let block_size = (hdr >> 3) as usize;
    let payload_len = match block_type {
        0 | 2 => block_size,
        1 => 1,
        _ => return true, // Reserved block type: let FrameDecoder return an error.
    };
    let checksum_len = if last_block && has_checksum { 4 } else { 0 };
    buf.len()
        >= 3usize
            .saturating_add(payload_len)
            .saturating_add(checksum_len)
}

/// Decompresses all concatenated frames in `src` (skipping skippable frames)
/// into `dst`, returning `ZSTD_ERR` if the decoded output exceeds `dst.len()`.
pub(super) fn decompress_exact(src: &[u8], dst: &mut [u8]) -> usize {
    let mut rest = src;
    let mut total = 0;
    while !rest.is_empty() {
        match skippable_frame_len(rest) {
            Skippable::Complete(len) => {
                rest = &rest[len..];
                continue;
            }
            Skippable::Incomplete => return ZSTD_ERR,
            Skippable::None => {}
        }
        let mut cursor = io::Cursor::new(rest);
        let mut decoder = match ruzstd::decoding::StreamingDecoder::new(&mut cursor) {
            Ok(d) => d,
            Err(_) => return ZSTD_ERR,
        };
        while total < dst.len() {
            match decoder.read(&mut dst[total..]) {
                Ok(0) => break,
                Ok(n) => total += n,
                Err(_) => return ZSTD_ERR,
            }
        }
        if total == dst.len() {
            let mut extra = [0u8; 1];
            match decoder.read(&mut extra) {
                Ok(0) => {}
                Ok(_) | Err(_) => return ZSTD_ERR,
            }
        }
        let consumed = usize::try_from(cursor.position()).unwrap_or(rest.len());
        if consumed == 0 {
            return ZSTD_ERR;
        }
        rest = &rest[consumed..];
    }
    total
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{StreamState, ZSTD_ERR, decompress_exact};

    fn skippable(payload: &[u8]) -> Vec<u8> {
        let mut frame = Vec::with_capacity(8 + payload.len());
        frame.extend_from_slice(&0x184D_2A50u32.to_le_bytes());
        frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        frame.extend_from_slice(payload);
        frame
    }

    #[test]
    fn decompress_exact_handles_truncation_multiframe_and_skippable() {
        let a = b"frame one payload ".repeat(8);
        let b = b"frame two payload ".repeat(8);
        let mut combined = skippable(b"meta");
        combined.extend_from_slice(&zstd::bulk::compress(&a, 3).expect("compress a"));
        combined.extend_from_slice(&skippable(b"gap"));
        combined.extend_from_slice(&zstd::bulk::compress(&b, 3).expect("compress b"));

        let mut expected = a;
        expected.extend_from_slice(&b);

        let mut exact = vec![0u8; expected.len()];
        assert_eq!(decompress_exact(&combined, &mut exact), expected.len());
        assert_eq!(exact, expected);

        let mut too_small = vec![0u8; expected.len() - 1];
        assert_eq!(decompress_exact(&combined, &mut too_small), ZSTD_ERR);
    }

    #[test]
    fn stream_state_decodes_multiframe_skippable_and_small_chunks() {
        let a: Vec<u8> = (0u32..2000).flat_map(|i| i.to_le_bytes()).collect();
        let b: Vec<u8> = (2000u32..4000).flat_map(|i| i.to_le_bytes()).collect();
        let mut combined = skippable(b"hdr");
        combined.extend_from_slice(&zstd::bulk::compress(&a, 3).expect("compress a"));
        combined.extend_from_slice(&skippable(b"mid"));
        combined.extend_from_slice(&zstd::bulk::compress(&b, 3).expect("compress b"));

        let mut expected = a;
        expected.extend_from_slice(&b);

        // Test both tiny chunks (32B) and all-at-once (concatenated frames in one buffer).
        for chunk_size in [32usize, combined.len()] {
            let mut state = StreamState::default();
            let mut chunks = combined.chunks(chunk_size);
            let mut out = Vec::new();
            let mut buf = [0u8; 256];
            loop {
                let src = chunks.next().unwrap_or(&[]);
                let (n, done) = state.step(src, &mut buf).expect("stream step");
                out.extend_from_slice(&buf[..n]);
                if done {
                    break;
                }
            }
            assert_eq!(out, expected, "chunk_size={chunk_size}");
        }
    }
}
